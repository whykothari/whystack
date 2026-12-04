use super::*;
use crate::stack::rules::strings;
use mode::{ModeAsk, Seen};
use modefile::{file_sum, set_mode};

pub fn unhide(ctx: &mut Ctx, dir: &Path) {
    if !top::is_git(dir) {
        return;
    }
    let Some(path) = runner::run_ok(Spec::new("git").arg("-C").arg(dir).args([
        "rev-parse",
        "--git-path",
        "info/exclude",
    ])) else {
        return;
    };
    let path = PathBuf::from(path.trim());
    let exclude = if path.is_absolute() {
        path
    } else {
        dir.join(path)
    };
    let Ok(text) = fs::read_to_string(&exclude) else {
        return;
    };
    for line in [".claude/settings.local.json", ".codex/"] {
        if text.lines().any(|l| l == line) {
            ctx.say(format!(
                "{} hides {line} from git. An older whystack added that line. Remove it if you want git to see the file",
                short(&exclude)
            ));
        }
    }
}

pub fn trust_codex(ctx: &mut Ctx, dir: &Path, row: &mut Owned) -> Result<(), String> {
    let home = ctx.env.codex_home();
    let mut cfg = ctx.read_json(&home)?.unwrap_or(json!({}));
    let d = dir.display().to_string();
    if cfg["projects"][&d]["trust_level"] == "trusted" {
        return Ok(());
    }
    jsonpath::set(
        &mut cfg,
        &["projects".into(), d.clone(), "trust_level".into()],
        json!("trusted"),
    );
    ctx.write_json(&home, &cfg)?;
    row.codex_trust = true;
    ctx.log_change(&home, "none", &format!("trusted {} for Codex", short(dir)));
    ctx.say("Codex reads .codex/config.toml only in a trusted project, so whystack added this to ~/.codex/config.toml:");
    ctx.raw(format!("  [projects.\"{d}\"]"));
    ctx.raw("  trust_level = \"trusted\"");
    let files: Vec<(PathBuf, Option<String>)> = top::codex_files(dir)
        .into_iter()
        .map(|f| {
            let path = dir.join(f);
            let sum = ctx
                .view
                .read(&path)
                .ok()
                .flatten()
                .map(|t| crate::hash::sha256(t.as_bytes()));
            (path, sum)
        })
        .collect();
    ctx.trust = Some(Trust {
        dir: dir.to_path_buf(),
        files,
    });
    Ok(())
}

fn install_missing(ctx: &mut Ctx, pick: &Value) -> Result<(), String> {
    let market = ctx.env.market();
    let known: Vec<String> = ctx
        .env
        .stack
        .plugins()
        .iter()
        .filter_map(|p| p.get("name").and_then(Value::as_str).map(str::to_string))
        .collect();
    let ours: Vec<String> = strings(&pick["plugins"])
        .into_iter()
        .filter_map(|p| p.strip_suffix(&format!("@{market}")).map(str::to_string))
        .collect();
    let unknown: Vec<&String> = ours.iter().filter(|p| !known.contains(p)).collect();
    if !unknown.is_empty() {
        let list: Vec<&str> = unknown.iter().map(|s| s.as_str()).collect();
        ctx.say(format!(
            "warning: these names in inherit are no plugin in the stack: {}",
            list.join(" ")
        ));
    }
    let hashes = ctx.env.plugin_hashes();
    let missing: Vec<String> = ours
        .into_iter()
        .filter(|p| known.contains(p))
        .filter(|p| {
            ["claude", "codex"].iter().any(|tool| {
                runner::find(tool).is_some()
                    && ctx
                        .state_file(&hashes.join(format!("{tool}.{market}.{p}")))
                        .is_none()
            })
        })
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    let verb = if ctx.dry { "would install" } else { "installs" };
    ctx.say(format!(
        "{verb} the plugins of this mode in Claude and Codex, off outside this project: {}",
        missing.join(" ")
    ));
    if plugins::register(ctx, Some(&missing)).is_err() {
        ctx.say("warning: whystack could not install the plugins of this mode. Run whystack link, then pick the mode again");
    }
    Ok(())
}

pub fn apply_mode(
    ctx: &mut Ctx,
    ask: &ModeAsk,
    seen: &Seen,
    name: &str,
    codex_trust: String,
    tracked: Vec<String>,
) -> Result<(), String> {
    let dir = seen.dir.clone();
    let project = dir.join(".whystack/config.toml");
    let project_copy = ctx.view.at(&project)?;
    let settings_from = (!ask.only).then_some(project_copy.as_path());
    let stack = Stack::load(ctx.env.repo())?;
    let mut cfg = stack.role_config(name, settings_from)?;
    if let Some(off) = &ask.mcp_off {
        cfg["mcp_off"] = json!(off);
    }
    let pick = stack.role_pick(name, &cfg, settings_from)?;
    install_missing(ctx, &pick)?;
    let (main_claude, main_codex) = match &seen.main {
        Some(main) => (
            Some(values::main_default(ctx, main, "claude")?),
            Some(values::main_default(ctx, main, "codex")?),
        ),
        None => (None, None),
    };
    let mcp = pick["mcp"].clone();
    if let Some(row) = seen.owned.as_ref().filter(|o| o.has_mode()) {
        unuse::undo_ready(ctx, &dir, row)?;
    }
    set_mode(ctx, &project, name, true)?;
    mode::set_off(ctx, ask, &project)?;
    let http = |v: &Value| {
        let mut v = v.clone();
        if v["type"] == "streamable-http" {
            v["type"] = json!("http");
        }
        v
    };
    let keep: Value = Value::Object(
        mcp.as_object()
            .into_iter()
            .flatten()
            .map(|(k, v)| (k.clone(), http(v)))
            .collect(),
    );
    let kept = unuse::unuse(ctx, &dir, seen.owned.as_ref(), Some(&keep))?;
    if let Some(main) = &seen.main
        && !seen.had
    {
        unuse::worktree_seed(ctx, &dir, main)?;
    }
    set_mode(ctx, &project, name, false)?;
    unhide(ctx, &dir);
    let mut row = Owned::new(&dir);
    row.codex_declined = ask.no_trust;
    row.name = Some(name.to_string());
    row.worktree = seen.main.clone();
    row.id = seen.main.as_ref().and_then(|_| top::worktree_id(&dir));
    let values = values::mode_values(ctx, name, &cfg, &pick, settings_from)?;
    let keys = values["claude"].clone();
    let settings = dir.join(".claude/settings.local.json");
    let have = ctx.read_json(&settings)?.unwrap_or(json!({}));
    let base = main_claude.unwrap_or_else(|| have.clone());
    let mut old = jsonpath::keep_old(&base, &values::keys_of(&keys));
    ctx.write_json(&settings, &jsonpath::merge(&have, &keys))?;
    jsonpath::note_wrote(&mut old, &ctx.read_json(&settings)?.unwrap_or_default());
    row.claude_old = Some(old);
    row.claude_keys = Some(json!(keys.as_object().map(|m| m.keys().cloned().collect::<Vec<_>>()).unwrap_or_default()));
    let d = dir.display().to_string();
    for (server, def) in mcp.as_object().cloned().unwrap_or_default() {
        let def = http(&def);
        let claude_file = ctx.env.claude_json();
        let claude = ctx.read_json(&claude_file).ok().flatten();
        if kept.contains(&server) {
            row.claude_mcp.push(server);
        } else if claude
            .as_ref()
            .is_some_and(|c| !c["projects"][&d]["mcpServers"][&server].is_null())
        {
            ctx.say(format!(
                "Claude has an MCP server {server} in {} already, so whystack keeps it and adds none",
                short(&dir)
            ));
        } else if off::claude_add(ctx, &dir, &server, &def) {
            row.claude_mcp.push(server);
        } else {
            ctx.say(format!("warning: Claude did not add the MCP server {server}"));
        }
    }
    let mcp_off = strings(&cfg["mcp_off"]);
    row.claude_off = off::claude_off(ctx, &dir, &mcp_off);
    row.copilot_off = off::copilot_off(ctx, &dir, &mcp_off);
    row.cursor_off = off::cursor_off(ctx, &dir, &mcp_off);
    let codex_file = dir.join(".codex/config.toml");
    let mut have_servers: Vec<String> = Vec::new();
    for src in [ctx.env.codex_home(), codex_file.clone()] {
        if let Some(v) = ctx.read_json(&src)? {
            have_servers.extend(v["mcp_servers"].as_object().into_iter().flatten().map(|(k, _)| k.clone()));
        }
    }
    let off_map: serde_json::Map<String, Value> = mcp_off
        .iter()
        .filter(|s| have_servers.contains(s))
        .map(|s| (s.clone(), json!({ "enabled": false })))
        .collect();
    let mut codex = values["codex"].clone();
    if !off_map.is_empty() {
        codex = jsonpath::merge(&codex, &json!({ "mcp_servers": off_map }));
    }
    if codex != json!({}) {
        let have = ctx.read_json(&codex_file)?.unwrap_or(json!({}));
        let base = main_codex.unwrap_or_else(|| have.clone());
        let mut old = jsonpath::keep_old(&base, &values::keys_of(&codex));
        ctx.write_json(&codex_file, &jsonpath::merge(&have, &codex))?;
        jsonpath::note_wrote(&mut old, &ctx.read_json(&codex_file)?.unwrap_or_default());
        row.codex_old = Some(old);
        row.codex_file = true;
        if codex_trust == "untrusted" {
            ctx.say(format!(
                "Codex marks {} untrusted, so it does not read .codex/config.toml. whystack keeps that choice: change it in ~/.codex/config.toml",
                short(&dir)
            ));
        } else if ask.only && codex_trust.is_empty() && !tracked.is_empty() {
            ctx.say(format!(
                "warning: the project has {}, so whystack does not trust it in Codex, and Codex does not get the mode here",
                tracked.join(" ")
            ));
        } else if ask.no_trust && codex_trust.is_empty() {
            ctx.say(format!(
                "you chose not to trust {} in Codex, so Codex does not get the mode there",
                short(&dir)
            ));
        } else {
            trust_codex(ctx, &dir, &mut row)?;
        }
    }
    if !ask.only && ctx.view.exists(&project) {
        row.approved = file_sum(ctx, &project);
    }
    ctx.set_owned(&dir, Some(row));
    ctx.say(format!(
        "{} now uses the mode {name}. Start a new agent session there: Claude and Codex read the mode when a session starts.",
        short(&dir)
    ));
    if top::is_git(&dir) {
        ctx.say(format!(
            "{} holds the pick. Commit it, or leave it out of git: that is your call.",
            short(&project)
        ));
    } else {
        ctx.say(format!("{} holds the pick.", short(&project)));
        ctx.say(format!("The project has no git, so start Claude in {} itself. A Claude session in a subfolder gets no mode.", short(&dir)));
        ctx.say(format!(
            "To start Claude in a subfolder, run: claude --settings {}/.claude/settings.local.json",
            short(&dir)
        ));
        ctx.say("That gives the settings of the mode, but not its MCP servers.");
    }
    Ok(())
}
