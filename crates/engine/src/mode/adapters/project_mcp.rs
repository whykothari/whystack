use super::*;
use serde_json::Map;
use whystack_stack::{stack_files::read_json, text_checks::simple_name};

#[derive(Clone, Copy, PartialEq)]
pub enum Format {
    Shared,
    VsCode,
    Cursor,
    Grok,
    OpenCode,
    Antigravity,
}
use Format::*;

pub fn selected(stack: &Stack, pick: &Value, off: &[String]) -> Result<Map<String, Value>, String> {
    let mut out = Map::new();
    let suffix = format!("@{}", stack.market["name"].as_str().unwrap_or("null"));
    for plugin in strings(&pick["plugins"]) {
        let Some(tool) = plugin.strip_suffix(&suffix).filter(|s| simple_name(s, "_-")) else { continue };
        let file = stack.root.join(whystack_stack::registry::PLUGINS).join(tool).join("mcp.json");
        if !whystack_stack::repo::is_plain_file(&stack.root, &file) {
            continue;
        }
        let data = read_json(&file)?;
        let servers = data["mcpServers"].as_object().ok_or_else(|| format!("{} needs mcpServers", short(&file)))?;
        for (name, server) in servers {
            if off.contains(name) {
                continue;
            }
            if out.insert(name.clone(), server.clone()).is_some_and(|prior| prior != *server) {
                return Err(format!("two plugins define different MCP servers named {name}"));
            }
        }
    }
    Ok(out)
}

impl Format {
    fn root(self) -> &'static [&'static str] {
        match self {
            VsCode => &["servers"],
            Grok => &["mcp_servers"],
            OpenCode => &["mcp", "servers"],
            _ => &["mcpServers"],
        }
    }

    fn shape(self, mut server: Value) -> Value {
        let local = server["command"].is_string();
        let map = server.as_object_mut().unwrap();
        map.shift_remove("type");
        match self {
            Shared if !local => server["type"] = json!("http"),
            VsCode => server["type"] = json!(if local { "stdio" } else { "http" }),
            OpenCode if local => {
                let mut cmd = vec![map.shift_remove("command").unwrap()];
                cmd.extend(map.shift_remove("args").and_then(|a| a.as_array().cloned()).unwrap_or_default());
                let env = map.shift_remove("env").unwrap_or(json!({}));
                server = json!({"type":"local","command":cmd,"environment":env});
            }
            OpenCode => server["type"] = json!("remote"),
            Antigravity if !local => server["serverUrl"] = map.shift_remove("url").unwrap(),
            _ => {}
        }
        server
    }
}

impl ModeAdapter for Format {
    fn project_ids(&self) -> &'static [&'static str] {
        match self {
            Shared => &["copilot", "muse"],
            VsCode => &["vscode"],
            Cursor => &["cursor"],
            Grok => &["grok"],
            OpenCode => &["opencode"],
            Antigravity => &["antigravity"],
        }
    }
    fn id(&self) -> &'static str {
        self.project_ids()[0]
    }
    fn settings(&self) -> Option<OwnedFile> {
        let rel = whystack_providers::agents::adapters::agent(self.id())?.project_files[0];
        Some(OwnedFile { rel, remove_empty: false, prune: usize::from(rel.contains('/')) })
    }
    fn apply(&self, ctx: &mut Ctx, job: &ModeJob, row: &mut ProjectMode) -> Result<(), String> {
        if job.servers.is_empty() {
            return Ok(());
        }
        let file = self.settings().unwrap().checked_path(job.dir)?;
        let made = !ctx.view.exists(&file);
        let have = ctx.read_json(&file)?.unwrap_or(json!({}));
        let mut existing = &have;
        for name in self.root() {
            if !existing.is_object() {
                return Err(format!("invalid MCP settings in {}", short(&file)));
            }
            let Some(next) = existing.get(*name) else { break };
            existing = next;
        }
        let path: Vec<_> = self.root().iter().map(|s| s.to_string()).collect();
        let current = json_paths::get(&have, &path);
        if current.is_some_and(|v| !v.is_object()) {
            return Err(format!("invalid MCP settings in {}", short(&file)));
        }
        let mut add = Map::new();
        let mut list = vec![];
        for (name, raw) in job.servers {
            let (server, vars) = match references::prepare(*self, job.agents.on("muse"), name, raw.clone()) {
                Ok(found) => found,
                Err(e) => {
                    ctx.say(format!("warning: {e}, so whystack leaves it out of {}", short(&file)));
                    continue;
                }
            };
            let skip = *self == Antigravity && !vars.is_empty();
            let present = current.is_some_and(|v| v.get(name).is_some());
            if skip {
                ctx.say(format!("Antigravity cannot read secrets from the environment, so whystack skips {name}"));
            } else if !present {
                add.insert(name.clone(), self.shape(server));
            }
            list.push(json!({"name":name,"vars":vars,"skipped":skip,"existing":present}));
        }
        row.set(self.id(), "servers", list);
        if !add.is_empty() {
            let paths: Vec<_> = add
                .keys()
                .map(|key| {
                    let mut at = path.clone();
                    at.push(key.clone());
                    at
                })
                .collect();
            let mut keys = json!({});
            json_paths::set(&mut keys, &path, Value::Object(add));
            let mut old = write_paths(ctx, &file, &keys, None, &paths)?;
            for n in 1..=path.len() {
                if json_paths::get(&have, &path[..n]) == Some(&json!({})) {
                    old[0]["emptyParent"] = json!(path[..n]);
                }
            }
            row.set(self.id(), "made", made);
            row.set(self.id(), "old", old);
        }
        Ok(())
    }
}
