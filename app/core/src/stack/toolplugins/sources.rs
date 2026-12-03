use super::*;

pub fn dirs(path: &Path) -> Vec<(String, PathBuf)> {
    let mut list: Vec<(String, PathBuf)> = fs::read_dir(path)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
        .collect();
    list.sort();
    list
}

pub fn plugin_state(agent: &str, home: &Path, id: &str) -> &'static str {
    let on = if agent == "Claude" {
        let installed = read_json(&claude_home(home).join("plugins/installed_plugins.json"));
        if installed["plugins"][id].is_null() {
            return "not installed";
        }
        read_json(&claude_home(home).join("settings.json"))["enabledPlugins"][id] != false
    } else {
        let table = &read_toml(&codex_config(home))["plugins"][id];
        if table.is_null() {
            return "not installed";
        }
        table["enabled"] != false
    };
    if on { "on" } else { "off" }
}

pub fn skill_sources(home: &Path, name: &str) -> Vec<Value> {
    let (plugin, skill) = name
        .split_once(':')
        .map_or((None, name), |(p, s)| (Some(p), s));
    let mut found = Vec::new();
    for (agent, cache) in [
        ("Claude", claude_home(home).join("plugins/cache")),
        ("Codex", home.join(".codex/plugins/cache")),
    ] {
        for (market, market_dir) in dirs(&cache) {
            for (name, plugin_dir) in dirs(&market_dir) {
                if plugin.is_some_and(|p| p != name) {
                    continue;
                }
                let hit = dirs(&plugin_dir)
                    .into_iter()
                    .map(|(_, v)| v.join("skills").join(skill))
                    .find(|d| d.join("SKILL.md").is_file());
                if let Some(dir) = hit.or_else(|| plugin.map(|_| plugin_dir.clone())) {
                    let id = format!("{name}@{market}");
                    let state = plugin_state(agent, home, &id);
                    found.push(json!({ "agent": agent, "plugin": id, "state": state, "path": short(&dir) }));
                }
            }
        }
    }
    let catalog = home.join(".codex/.tmp/plugins/plugins");
    for (name, dir) in dirs(&catalog) {
        let skill_dir = dir.join("skills").join(skill);
        if plugin.is_none_or(|p| p == name) && skill_dir.join("SKILL.md").is_file() {
            found.push(json!({ "agent": "Codex", "plugin": name, "state": "not installed", "path": short(&skill_dir) }));
        }
    }
    if plugin.is_none() {
        for (agent, dir) in [
            ("Claude", claude_home(home).join("skills")),
            ("Codex", home.join(".codex/skills")),
            ("Shared", home.join(".agents/skills")),
        ] {
            let skill_dir = dir.join(skill);
            if skill_dir.join("SKILL.md").is_file() {
                found.push(json!({ "agent": agent, "plugin": null, "state": "user skill", "path": short(&skill_dir) }));
            }
        }
    }
    found
}

pub fn skill_sources_json(names: &str) -> Result<String, String> {
    let home = home().ok_or("cannot find the home folder")?;
    let skills: Vec<Value> = names
        .split(',')
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(|n| json!({ "name": n, "sources": skill_sources(&home, n) }))
        .collect();
    Ok(json!({ "skills": skills }).to_string())
}
