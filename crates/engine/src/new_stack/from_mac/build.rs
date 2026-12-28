use super::{Built, Left, Want, rows, secrets, skills};
use crate::device::adapters::hooks::import;
use crate::new_stack::adapters::{home_markets, home_rules, home_servers};
use crate::new_stack::write_empty;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use whystack_base::run_program;
use whystack_stack::find_stack::short;
use whystack_stack::roles::{mode_name_free_in, new_servers, with_list, write_deps};
use whystack_stack::{Stack, registry};

const SETTINGS: &str = "agents/stack.toml";
const CORE: &str = "roles/core/core/core.toml";

struct Server {
    name: String,
    old: String,
    plugin: Value,
    on: Vec<String>,
}

fn text(stack: &Path, rel: &str) -> Result<String, String> {
    fs::read_to_string(stack.join(rel)).map_err(|e| format!("cannot read {rel}: {e}"))
}

fn write(stack: &Path, rel: &str, text: &str) -> Result<(), String> {
    fs::write(stack.join(rel), text).map_err(|e| format!("cannot write {rel}: {e}"))
}

pub fn put_servers(stack: &Path, list: &[Value]) -> Result<(), String> {
    let made = new_servers(stack, &json!({ "servers": list }), &|name| Err(format!("{name} has no definition")))?;
    for (rel, body) in &made.files {
        let parent = stack.join(rel).parent().map(Path::to_path_buf).unwrap_or_default();
        fs::create_dir_all(&parent).map_err(|e| format!("cannot make {}: {e}", parent.display()))?;
        write(stack, rel, body)?;
    }
    for (rel, body) in whystack_stack::plugins::market_files(stack, &made.entries)? {
        write(stack, &rel, &body)?;
    }
    Ok(())
}

pub fn plugin_taken(stack: &Path, name: &str) -> bool {
    mode_name_free_in(stack, name).is_err() || whystack_stack::plugins::plugin_folder(stack, name).is_some()
}

fn servers(built: &mut Built, want: &Want, scratch: &Path) -> Result<Vec<String>, String> {
    let mut kept: Vec<Server> = Vec::new();
    for agent in &want.agents {
        for row in home_servers::found(agent, &want.home) {
            if row.name.starts_with("whystack") {
                continue;
            }
            let plugin = match row.plugin() {
                Ok(_) if row.moves && run_program::find(agent).is_none() => {
                    Err(format!("The {agent} command is not installed, so a plugin cannot start it."))
                }
                found => found,
            };
            let plugin = match plugin {
                Ok(plugin) => plugin,
                Err(why) => {
                    built.left.push(Left::new(&row.name, "server", &why));
                    continue;
                }
            };
            let base = skills::slug(&row.name);
            let at =
                kept.iter().position(|s| skills::slug(&s.old) == base && s.plugin == plugin).unwrap_or_else(|| {
                    let taken = |n: &str| kept.iter().any(|s| s.name == n) || plugin_taken(&built.stack, n);
                    let name = skills::free_name(&base, agent, taken);
                    kept.push(Server { name, old: row.name.clone(), plugin, on: Vec::new() });
                    kept.len() - 1
                });
            if row.on() {
                kept[at].on.push(agent.clone());
            }
            if row.moves {
                row.take_out(&mut built.edits)?;
            }
            let renamed = (kept[at].name != row.name).then_some(row.name.as_str());
            built.items.add("servers", &kept[at].name, &short(&row.file), renamed);
        }
    }
    let list: Vec<Value> = kept.iter().map(|s| json!({ "name": s.name, "definition": s.plugin })).collect();
    put_servers(&built.stack, &list)?;
    let market = Stack::load(&built.stack)?.market["name"].as_str().unwrap_or_default().to_string();
    for server in &kept {
        import::set_on(scratch, &built.stack, &format!("{}@{market}", server.name), &server.on)?;
        built.shown.push(format!("plugins/{}/mcp.json", server.name));
    }
    Ok(kept.into_iter().filter(|s| !s.on.is_empty()).map(|s| s.name).collect())
}

pub fn build(room: &Path, want: &Want) -> Result<Built, String> {
    let (stack, scratch) = (room.join("stack"), room.join("home"));
    fs::create_dir(&scratch).map_err(|e| format!("cannot make a folder for the preview: {e}"))?;
    write_empty(&stack)?;
    let mut built = Built { stack: stack.clone(), ..Built::default() };

    let runs = |agent: &String| {
        !crate::device::adapters::all().iter().any(|a| a.id() == agent) || run_program::find(agent).is_some()
    };
    let ready: Vec<String> = want.agents.iter().filter(|a| runs(a)).cloned().collect();
    let hooks = import::move_all(&want.home, &scratch, &stack, &ready, secrets::holds_secret)?;
    built.left.extend(hooks.left.iter().map(|(name, why)| Left::new(name, "hook", why)));
    let waiting: Vec<String> = want.agents.iter().filter(|a| !runs(a)).cloned().collect();
    built.left.extend(
        import::names(&want.home, &waiting, secrets::holds_secret).iter().map(|name| {
            Left::new(name, "hook", "The command of its agent is not installed, so a plugin cannot run it.")
        }),
    );
    let mut inherit = Vec::new();
    for (name, from) in &hooks.names {
        for file in from {
            built.items.add("hooks", name, file, None);
        }
        built.shown.push(format!("hooks/{name}/hooks/hooks.json"));
        inherit.push(name.clone());
    }
    built.trust = hooks.trust;
    built.edits = hooks.edits;
    inherit.extend(servers(&mut built, want, &scratch)?);

    let mut settings = text(&stack, SETTINGS)?;
    for agent in &want.agents {
        for plugin in home_markets::record(agent, &want.home, &mut settings) {
            match plugin.why_left {
                Some(why) => built.left.push(Left::new(&plugin.id, "plugin", &why)),
                None => built.items.add("plugins", &plugin.id, plugin.file, None),
            }
        }
        for name in home_markets::subagents(agent, &want.home) {
            built.left.push(Left::new(&name, "subagent", "Subagents stay in their agent."));
        }
    }
    write(&stack, SETTINGS, &settings)?;

    let names = skills::add(&mut built, want)?;
    home_rules::add(&mut built, want)?;
    let core = with_list(&text(&stack, CORE)?, "skills", &names)?;
    write(&stack, CORE, &with_list(&core, "inherit", &inherit)?)?;
    registry::refresh(&Stack::load(&stack)?, &[])?;
    write_deps(&stack)?;
    built.shown.extend([CORE.to_string(), SETTINGS.to_string()]);
    rows::add(&mut built, want)?;
    Ok(built)
}
