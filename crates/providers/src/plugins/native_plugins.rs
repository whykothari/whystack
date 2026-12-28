use super::*;
use std::collections::BTreeMap;

pub struct Plugin {
    pub id: String,
    pub path: PathBuf,
    pub on: bool,
}

pub fn strings(value: &Value) -> impl Iterator<Item = &str> {
    value.as_array().into_iter().flatten().filter_map(Value::as_str)
}

pub fn contains(value: &Value, name: &str) -> bool {
    strings(value).any(|s| s == name)
}

pub fn expand(home: &Path, base: &Path, path: &str) -> PathBuf {
    match path.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None => base.join(path),
    }
}

pub fn cli_plugin(p: &Value, home: &Path) -> Option<Plugin> {
    let name = p["name"].as_str().or(p["id"].as_str())?;
    let on = p["enabled"].as_bool().or_else(|| p["disabled"].as_bool().map(|v| !v))?;
    let market = p["marketplace"].as_str().filter(|s| !s.is_empty());
    let id = market.map_or_else(|| name.to_string(), |m| format!("{name}@{m}"));
    let path =
        p["rootPath"].as_str().or(p["path"].as_str()).or(p["installPath"].as_str()).map(PathBuf::from).unwrap_or_else(
            || {
                let base = home.join(".copilot/installed-plugins").join(market.unwrap_or("_direct"));
                dirs(&base)
                    .into_iter()
                    .find(|(n, path)| n == name || manifest_name(path, false).as_deref() == Some(name))
                    .map_or_else(|| base.join(name), |(_, path)| path)
            },
        );
    Some(Plugin { id, path, on })
}

pub fn manifest_name(folder: &Path, agy: bool) -> Option<String> {
    let files = if agy {
        ["plugin.json", ".antigravity-plugin/plugin.json", ".gemini-plugin/plugin.json"]
    } else {
        ["plugin.json", ".claude-plugin/plugin.json", ".grok-plugin/plugin.json"]
    };
    files
        .iter()
        .find_map(|file| read_json(&folder.join(file))["name"].as_str().filter(|s| !s.is_empty()).map(String::from))
}

pub fn plugin_paths(path: &Path, agy: bool) -> Vec<(String, PathBuf)> {
    if let Some(name) = manifest_name(path, agy) {
        return vec![(name, path.to_owned())];
    }
    dirs(path).into_iter().filter_map(|(_, dir)| Some((manifest_name(&dir, agy)?, dir))).collect()
}

pub fn agy_plugins(home: &Path, base: &Path, project: bool) -> Vec<Plugin> {
    let config = base.join(if project { ".agents" } else { ".gemini/config" });
    let manifest = read_json(&config.join("plugins.json"));
    let mut found = BTreeMap::new();
    for (name, path) in plugin_paths(&config.join("plugins"), true) {
        found.insert(name, path);
    }
    for entry in manifest["entries"].as_array().into_iter().flatten() {
        if let Some(path) = entry["path"].as_str() {
            for (name, path) in plugin_paths(&expand(home, base, path), true) {
                if !contains(&entry["exclude"], &name) {
                    found.insert(name, path);
                }
            }
        }
    }
    found.into_iter().map(|(id, path)| Plugin { on: !contains(&manifest["exclude"], &id), id, path }).collect()
}

pub fn agy_project(home: &Path, dir: &Path, name: &str) -> Value {
    if contains(&read_json(&dir.join(".agents/plugins.json"))["exclude"], name) {
        return json!(false);
    }
    json!(agy_plugins(home, dir, true).iter().find(|p| p.id == name).map(|p| p.on))
}

pub fn cursor_plugins(home: &Path) -> Vec<Plugin> {
    dirs(&home.join(".cursor/plugins/local")).into_iter().map(|(id, path)| Plugin { id, path, on: true }).collect()
}

pub fn grok_trusted(home: &Path, dir: &Path) -> bool {
    let trust = read_toml(&home.join(".grok/trusted_folders.toml"));
    real(dir).ancestors().find_map(|d| trust["folders"][d.to_str()?]["trusted"].as_bool()).unwrap_or(false)
}

fn grok_paths(home: &Path, base: &Path, settings: &Value) -> Vec<(String, PathBuf)> {
    strings(&settings["paths"]).flat_map(|p| plugin_paths(&expand(home, base, p), false)).collect()
}

pub fn grok_plugins(home: &Path, dir: Option<&Path>) -> Vec<Plugin> {
    let config = read_toml(&home.join(".grok/config.toml"));
    let settings = &config["plugins"];
    let mut found = BTreeMap::new();
    let claude = read_json(&home.join(".claude/settings.json"));
    let installed = read_json(&home.join(".claude/plugins/installed_plugins.json"));
    for (id, list) in installed["plugins"].as_object().into_iter().flatten() {
        let name = id.split('@').next().unwrap_or(id);
        if let Some(path) = list
            .as_array()
            .into_iter()
            .flatten()
            .find(|item| item["scope"] == "user")
            .and_then(|item| item["installPath"].as_str())
        {
            let enabled = claude["enabledPlugins"]
                .as_object()
                .into_iter()
                .flatten()
                .filter(|(k, _)| k.split('@').next() == Some(name))
                .filter_map(|(_, v)| v.as_bool())
                .min()
                == Some(true);
            found.insert(name.to_owned(), (PathBuf::from(path), enabled));
        }
    }
    for (name, path) in dirs(&home.join(".grok/plugins")) {
        found.insert(name, (path, false));
    }
    for (name, path) in grok_paths(home, home, settings) {
        found.insert(name, (path, true));
    }
    let local = dir.map(|d| read_toml(&d.join(".grok/config.toml"))).unwrap_or_default();
    let project = &local["plugins"];
    if let Some(dir) = dir.filter(|d| grok_trusted(home, d)) {
        for base in up_to_repo_root(dir).into_iter().rev() {
            for folder in [".claude/plugins", ".grok/plugins"] {
                for (name, path) in plugin_paths(&base.join(folder), false) {
                    let enabled = contains(&project["enabled"], &name) && real(&path).starts_with(real(base));
                    found.insert(name, (path, enabled));
                }
            }
        }
        for (name, path) in grok_paths(home, dir, project) {
            found.entry(name).or_insert((path, true));
        }
    }
    found
        .into_iter()
        .map(|(id, (path, default))| {
            let on = (default || contains(&settings["enabled"], &id))
                && !contains(&settings["disabled"], &id)
                && !contains(&project["disabled"], &id);
            Plugin { id, path, on }
        })
        .collect()
}

pub fn grok_can_enable(home: &Path, dir: &Path, name: &str) -> bool {
    match grok_plugins(home, None).iter().find(|p| p.id == name) {
        Some(plugin) => plugin.on,
        None => {
            let config = read_toml(&home.join(".grok/config.toml"));
            grok_trusted(home, dir) && !contains(&config["plugins"]["disabled"], name)
        }
    }
}

pub fn grok_project(home: &Path, dir: &Path, name: &str) -> Value {
    let project = &read_toml(&dir.join(".grok/config.toml"))["plugins"];
    if contains(&project["disabled"], name) {
        return json!(false);
    }
    let added = grok_trusted(home, dir) && grok_paths(home, dir, project).iter().any(|(id, _)| id == name);
    if added && grok_can_enable(home, dir, name) { json!(true) } else { Value::Null }
}

pub fn copilot_value(dir: &Path, id: &str) -> Value {
    for folder in [".github/copilot", ".claude"] {
        for file in ["settings.local.json", "settings.json"] {
            let settings = read_json(&dir.join(folder).join(file));
            let values = &settings["enabledPlugins"];
            let name = id.split('@').next().unwrap_or(id);
            if let Some(on) = values[id].as_bool().or(values[name].as_bool()) {
                return json!(on);
            }
        }
    }
    Value::Null
}

pub fn native_plugins(agent: &str, home: &Path, dir: &Path, listed: Vec<Plugin>) -> Vec<Plugin> {
    let on_ids = |list: &[Plugin]| list.iter().filter(|p| p.on).map(|p| p.id.clone()).collect::<HashSet<_>>();
    let mut list = listed;
    let at_home;
    match agent {
        "grok" => {
            at_home = on_ids(&grok_plugins(home, None));
            list = grok_plugins(home, Some(dir));
        }
        "antigravity" => {
            for p in agy_plugins(home, home, false) {
                if !list.iter().any(|item| item.id == p.id) {
                    list.push(p)
                }
            }
            at_home = on_ids(&list);
            for p in agy_plugins(home, dir, true) {
                if !list.iter().any(|item| item.id == p.id) {
                    list.push(p);
                }
            }
            let excluded = &read_json(&dir.join(".agents/plugins.json"))["exclude"];
            for p in &mut list {
                p.on &= !contains(excluded, &p.id);
            }
        }
        "copilot" | "vscode" => {
            at_home = on_ids(&list);
            for p in &mut list {
                p.on = copilot_value(dir, &p.id).as_bool().unwrap_or(p.on);
            }
        }
        "cursor" => {
            list = cursor_plugins(home);
            at_home = on_ids(&list);
        }
        _ => return Vec::new(),
    }
    list.retain(|p| p.on || at_home.contains(&p.id));
    list
}

pub fn loaded_plugins(agent: &str, home: &Path, dir: &Path) -> Result<Vec<Plugin>, String> {
    let list = if matches!(agent, "copilot" | "vscode" | "antigravity") {
        cli_plugins(agent, home).ok_or("cannot read its plugin list")?
    } else {
        Vec::new()
    };
    Ok(native_plugins(agent, home, dir, list))
}

pub fn tool_of(id: &str) -> &str {
    id.split('@').next().unwrap_or(id)
}

pub fn stack_id(m: &Market, id: String) -> String {
    if m.tools.contains(&id) { format!("{id}@{}", m.name) } else { id }
}
