use super::*;
use crate::agents::{Agent as KnownAgent, adapters::acts, agent_bin, app_path};

pub struct ComputerSkill {
    pub name: String,
    pub plugin: Option<String>,
    pub path: PathBuf,
}

pub struct ComputerSkills {
    pub skills: Vec<ComputerSkill>,
    pub plugins_read: bool,
}

pub fn found_agents() -> Vec<&'static KnownAgent> {
    crate::agents::AGENTS.iter().filter(|a| agent_bin(a).is_some() || app_path(a.apps).is_some()).collect()
}

fn own(agent: &str, home: &Path) -> Vec<(String, PathBuf)> {
    if !matches!(agent, "claude" | "codex") {
        return home_skills(agent, home).into_iter().filter(|(.., on)| *on).map(|(n, p, _)| (n, p)).collect();
    }
    let off = match agent {
        "claude" => read_json(&claude_home(home).join("settings.json"))["skillOverrides"].clone(),
        _ => Value::Null,
    };
    let mut found: Vec<(String, PathBuf)> = Vec::new();
    for place in acts(agent).home_setup().skills.unwrap_or_default().iter().filter(|p| !p.contains("/.system")) {
        for (name, path) in skills_in(&home.join(place)) {
            if off[&name] != "off" && !found.iter().any(|(n, _)| *n == name) {
                found.push((name, path));
            }
        }
    }
    found
}

fn claude_plugins(home: &Path) -> Vec<Plugin> {
    let installed = read_json(&claude_home(home).join("plugins/installed_plugins.json"));
    let settings = read_json(&claude_home(home).join("settings.json"));
    let folder = |list: &Value| {
        let user = list.as_array()?.iter().find(|item| item["scope"] == "user")?;
        user["installPath"].as_str().map(PathBuf::from)
    };
    let plugins = installed["plugins"].as_object().into_iter().flatten();
    plugins
        .filter_map(|(id, list)| {
            Some(Plugin { id: id.clone(), path: folder(list)?, on: settings["enabledPlugins"][id] == true })
        })
        .collect()
}

fn codex_plugins(home: &Path) -> Vec<Plugin> {
    let config = read_toml(&codex_config(home));
    let plugins = config["plugins"].as_object().into_iter().flatten();
    plugins
        .filter_map(|(id, table)| {
            Some(Plugin { id: id.clone(), path: codex_plugin_folder(home, id)?, on: table["enabled"] != false })
        })
        .collect()
}

pub fn computer_skills(agent: &str, home: &Path, ask: bool) -> ComputerSkills {
    let plugins = match agent {
        "claude" => Some(claude_plugins(home)),
        "codex" => Some(codex_plugins(home)),
        "copilot" | "vscode" | "antigravity" if !ask => Some(Vec::new()),
        _ => loaded_plugins(agent, home, home).ok(),
    };
    let own = own(agent, home).into_iter().map(|(name, path)| ComputerSkill { name, plugin: None, path });
    let plugins_read = plugins.is_some();
    let more = plugins.into_iter().flatten().filter(|p| p.on).flat_map(|plugin| {
        let id = plugin.id;
        plugin_skills(&plugin.path).into_iter().map(move |(name, path)| ComputerSkill {
            name,
            plugin: Some(tool_of(&id).to_string()),
            path,
        })
    });
    ComputerSkills { skills: own.chain(more).collect(), plugins_read }
}
