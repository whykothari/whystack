use super::{AGENTS, Agent};
use crate::agents::{agent_bin, app_path, connected_agents};
use serde_json::{Value, json};
use whystack_base::run_program::{self, Spec};
use whystack_base::terminal;
use whystack_projects::workspace;

struct Entry {
    id: &'static str,
    label: String,
    agent: &'static Agent,
}

fn entries(state: &connected_agents::State, installed: impl Fn(&Agent) -> bool) -> Vec<Entry> {
    let mut rows = Vec::new();
    for agent in AGENTS.iter().filter(|a| state.usable(a.id) && !a.bins.is_empty()) {
        let mut add = |id, label| rows.push(Entry { id, label, agent });
        if agent.id == "vscode" {
            add(agent.id, agent.name.into());
            continue;
        }
        add(agent.id, format!("{} (terminal)", agent.name));
        match agent.id {
            "claude" if installed(agent) => add("claude-app", "Claude app".into()),
            "codex" if installed(agent) => add("codex-app", "Codex app".into()),
            _ => {}
        }
    }
    rows
}

fn available() -> Vec<Entry> {
    entries(&connected_agents::current().unwrap_or_default(), |a| app_path(a.apps).is_some())
}

pub fn list_json(dir: &str) -> Result<String, String> {
    workspace::allowed(dir)?;
    let rows: Vec<_> = available().iter().map(|e| json!({"id": e.id, "label": e.label})).collect();
    Ok(json!({"entries": rows}).to_string())
}

fn folder_url(dir: &str) -> String {
    use std::fmt::Write;
    let mut url = String::from("claude://code/new?folder=");
    for byte in dir.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            url.push(byte as char);
        } else {
            write!(url, "%{byte:02X}").unwrap();
        }
    }
    url
}

fn command(entry: &Entry, dir: &str) -> Result<Spec, String> {
    let mut open = Spec::new("/usr/bin/open");
    match entry.id {
        "claude-app" => open.arg(folder_url(dir)),
        "vscode" => open.args(["-a", "Visual Studio Code", dir]),
        "codex-app" => {
            let bin = agent_bin(entry.agent).ok_or("Cannot find the Codex command.")?;
            let mut app = Spec::new(bin);
            app.args(["app", dir]);
            return Ok(app);
        }
        id => {
            let name = entry.agent.bins[0];
            let path = agent_bin(entry.agent);
            let bin = path.as_deref().filter(|p| p.ends_with(name)).and_then(|p| p.to_str()).unwrap_or(name);
            let args = ["--cd", dir];
            return terminal::launch(dir, bin, if id == "codex" { &args } else { &[] });
        }
    };
    Ok(open)
}

pub fn open_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| e.to_string())?;
    let dir = workspace::allowed(value["dir"].as_str().ok_or("Missing folder.")?)?;
    if !dir.is_dir() || !dir.is_absolute() {
        return Err("Choose an existing project folder.".into());
    }
    let id = value["id"].as_str().ok_or("Missing agent.")?;
    let entry = available().into_iter().find(|e| e.id == id).ok_or("This agent is unavailable.")?;
    let mut spec = command(&entry, dir.to_str().ok_or("Invalid folder name.")?)?;
    let output = run_program::run(spec.with_stderr())?;
    if !output.ok {
        return Err(format!("Cannot open {}. {}", entry.label, output.stderr.trim()));
    }
    Ok(json!({"ok":true}).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connected_targets() {
        let ids: Vec<_> = AGENTS.iter().map(|a| a.id.to_string()).collect();
        let mut state = connected_agents::State { connected: ids.clone(), seen: ids, ..Default::default() };
        let menu = |state: &connected_agents::State, installed| {
            entries(state, |_| installed).into_iter().map(|e| e.id).collect::<Vec<_>>()
        };
        assert_eq!(
            menu(&state, true),
            [
                "claude",
                "claude-app",
                "codex",
                "codex-app",
                "antigravity",
                "grok",
                "cursor",
                "vscode",
                "copilot",
                "opencode",
                "muse"
            ]
        );
        assert_eq!(
            menu(&state, false),
            ["claude", "codex", "antigravity", "grok", "cursor", "vscode", "copilot", "opencode", "muse"]
        );
        state.connected.retain(|id| id == "claude" || id == "codex");
        state.seen.retain(|id| id != "claude");
        assert_eq!(menu(&state, true), ["codex", "codex-app"]);
    }

    #[test]
    fn folder_is_one_query_value() {
        assert_eq!(folder_url("/a b/it's&é"), "claude://code/new?folder=%2Fa%20b%2Fit%27s%26%C3%A9");
    }
}
