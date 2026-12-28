use super::*;
use crate::agents::{adapters::agent as agent_of, run_capped};

pub const ALL_AGENTS: [&str; 9] =
    ["claude", "codex", "cursor", "antigravity", "copilot", "vscode", "grok", "opencode", "pi"];

pub fn has_project(agent: &str) -> bool {
    project_file(agent).is_some()
}

pub fn each_project(agent: &str) -> bool {
    matches!(agent, "claude" | "codex" | "copilot" | "vscode")
}

pub fn project_note(agent: &str) -> Option<&'static str> {
    match agent {
        "cursor" => Some("Cursor has no project setting for plugins."),
        "grok" => {
            Some("Grok Build can turn on a plugin in one project only if the computer does not have the plugin yet.")
        }
        "antigravity" => {
            Some("Antigravity can turn on a plugin in one project only if the computer does not have the plugin yet.")
        }
        "copilot" | "vscode" => {
            Some("GitHub Copilot CLI and VS Code share this setting. It works after you trust the project there.")
        }
        _ => home_note(agent),
    }
}

pub fn home_note(agent: &str) -> Option<&'static str> {
    match agent {
        "opencode" => Some("OpenCode does not run these plugins. A mode still gives it the skills and MCP servers."),
        "pi" => Some("Pi does not run these plugins. A mode still gives it the skills and MCP servers."),
        "vscode" => Some("VS Code uses the plugins of GitHub Copilot CLI."),
        _ => None,
    }
}

pub fn project_file(agent: &str) -> Option<&'static str> {
    match agent {
        "claude" => Some(".claude/settings.local.json"),
        "codex" => Some(".codex/config.toml"),
        "copilot" | "vscode" => Some(".github/copilot/settings.local.json"),
        "antigravity" => Some(".agents/plugins.json"),
        "grok" => Some(".grok/config.toml"),
        _ => None,
    }
}

pub fn start_command(agent: &str) -> Option<&'static str> {
    if agent == "vscode" { Some("code .") } else { agent_of(agent)?.bins.first().copied() }
}

pub fn local_plugins(agent: &str, home: &Path) -> Option<PathBuf> {
    match agent {
        "cursor" => Some(home.join(".cursor/plugins/local")),
        "grok" => Some(home.join(".grok/plugins")),
        _ => None,
    }
}

pub fn read_agent(agent: &str, home: &Path, m: &Market, repo: &Path) -> Agent {
    match agent {
        "claude" => read_claude(home, m, repo),
        "codex" => read_codex(home, m, repo),
        _ => read_other(agent, home, m, repo),
    }
}

pub fn cli_list(agent: &str, home: &Path, args: &[&str]) -> Option<Vec<Value>> {
    let bin = crate::agents::bin_of(if agent == "vscode" { "copilot" } else { agent })?;
    let (ok, text) = run_capped(Spec::new(bin).current_dir(home).args(args), Duration::from_secs(15)).ok()?;
    let value: Value = serde_json::from_str(text.trim()).ok().filter(|_| ok)?;
    value.as_array().or_else(|| value["plugins"].as_array()).cloned()
}

pub fn cli_plugins(agent: &str, home: &Path) -> Option<Vec<Plugin>> {
    Some(cli_entries(agent, home)?.0)
}

pub fn cli_entries(agent: &str, home: &Path) -> Option<(Vec<Plugin>, Vec<String>)> {
    split_plugins(&cli_list(agent, home, &["plugin", "list", "--json"])?, home)
}

pub fn split_plugins(items: &[Value], home: &Path) -> Option<(Vec<Plugin>, Vec<String>)> {
    let mut list = Vec::new();
    let mut unreadable = Vec::new();
    for item in items.iter().filter(|p| p["source"] != "builtin") {
        match cli_plugin(item, home) {
            Some(plugin) => list.push(plugin),
            None => unreadable.push(item["name"].as_str().or(item["id"].as_str()).unwrap_or_default().to_string()),
        }
    }
    let unknown_format = list.is_empty() && !unreadable.is_empty();
    (!unknown_format).then_some((list, unreadable))
}

pub fn listed_plugins(agent: &str) -> Option<Vec<(String, bool)>> {
    Some(cli_plugins(agent, &home()?)?.into_iter().map(|p| (p.id, p.on)).collect())
}

fn copilot_market(home: &Path, m: &Market, repo: &Path) -> &'static str {
    let Some(items) = cli_list("copilot", home, &["plugin", "marketplace", "list", "--json"]) else { return "unknown" };
    let entry = items.iter().find(|p| p["name"] == m.name);
    let Some(entry) = entry else { return "missing" };
    let source = entry["source"].as_str().unwrap_or_default();
    market_state(Some(source.trim_start_matches("Local: ")), repo)
}

fn read_other(agent: &str, home: &Path, m: &Market, repo: &Path) -> Agent {
    let mut state = Agent { market: "ok", ..Agent::default() };
    let plugins = match agent {
        "grok" => grok_plugins(home, None),
        "cursor" => cursor_plugins(home),
        "opencode" | "pi" => return state,
        _ => {
            let Some((list, unreadable)) = cli_entries(agent, home) else {
                state.market = "unknown";
                return state;
            };
            state.unreadable = unreadable;
            if matches!(agent, "copilot" | "vscode") {
                state.market = copilot_market(home, m, repo);
            }
            list
        }
    };
    for p in plugins {
        let id = stack_id(m, p.id);
        state.added.insert(id.clone());
        state.every.insert(id, json!(p.on));
    }
    state
}
