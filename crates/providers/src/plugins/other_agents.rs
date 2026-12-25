use super::*;

pub const ALL_AGENTS: [&str; 6] = ["claude", "codex", "cursor", "antigravity", "copilot", "grok"];

pub fn has_project(agent: &str) -> bool {
    matches!(agent, "claude" | "codex")
}

pub fn project_note(agent: &str) -> Option<String> {
    (!has_project(agent))
        .then(|| format!("No per-project plugins in {}", crate::agents::connected_agents::name_of(agent)))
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
        _ => read_other(agent, home, m),
    }
}

pub fn listed_plugins(agent: &str) -> Option<Vec<(String, bool)>> {
    let bin = crate::agents::bin_of(agent)?;
    let (ok, text) = run_capped_all(Spec::new(bin).args(["plugin", "list", "--json"]), Duration::from_secs(15)).ok()?;
    let start = text.find(['[', '{'])?;
    let value: Value = serde_json::from_str(&text[start..]).ok().filter(|_| ok)?;
    let list = value.as_array().cloned().or_else(|| value["plugins"].as_array().cloned())?;
    Some(
        list.iter()
            .filter_map(|p| {
                let name = p["name"].as_str().or(p["id"].as_str())?.to_string();
                let off = p["enabled"] == false
                    || p["disabled"] == true
                    || p["state"].as_str().or(p["status"].as_str()).is_some_and(|s| s.contains("disabled"));
                Some((name, !off))
            })
            .collect(),
    )
}

fn read_other(agent: &str, home: &Path, m: &Market) -> Agent {
    let id = |tool: &str| format!("{tool}@{}", m.name);
    let mut added = HashSet::new();
    let mut every = Map::new();
    if let Some(dir) = local_plugins(agent, home) {
        for tool in m.tools.iter().filter(|t| dir.join(t).is_dir()) {
            added.insert(id(tool));
            every.insert(id(tool), json!(true));
        }
    } else {
        for (name, on) in listed_plugins(agent).unwrap_or_default() {
            let tool = name.split('@').next().unwrap_or_default();
            if m.tools.iter().any(|t| t == tool) {
                added.insert(id(tool));
                every.insert(id(tool), json!(on));
            }
        }
    }
    Agent { market: "ok", added, every }
}
