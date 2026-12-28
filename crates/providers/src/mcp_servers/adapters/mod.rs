use super::*;
use serde_json::Map;
use std::fs;
use whystack_base::config_text;

mod live;
mod shapes;
pub use live::checked_rows;
pub use shapes::*;

pub fn config_path(agent: &str, root: &Path, project: bool) -> Result<PathBuf, String> {
    let rel = match (agent, project) {
        ("cursor", _) => ".cursor/mcp.json",
        ("vscode", true) => ".vscode/mcp.json",
        ("vscode", false) if cfg!(target_os = "macos") => "Library/Application Support/Code/User/mcp.json",
        ("vscode", false) => ".config/Code/User/mcp.json",
        ("copilot", false) => ".copilot/mcp-config.json",
        ("copilot", true) => ".mcp.json",
        ("antigravity", false) => ".gemini/config/mcp_config.json",
        ("antigravity", true) => ".agents/mcp_config.json",
        ("pi", false) => ".pi/agent/mcp.json",
        ("pi", true) => ".pi/mcp.json",
        ("grok", _) => ".grok/config.toml",
        ("opencode", _) => {
            let path = if project { root.to_owned() } else { root.join(".config/opencode") };
            let json = path.join("opencode.json");
            let jsonc = path.join("opencode.jsonc");
            if jsonc.exists() && json.exists() {
                return Err("OpenCode has both opencode.json and opencode.jsonc here. Keep one file.".into());
            }
            return Ok(if jsonc.exists() { jsonc } else { json });
        }
        _ => return Err("Unknown MCP settings.".into()),
    };
    Ok(root.join(rel))
}

pub fn server_keys(agent: &str) -> &'static [&'static str] {
    match agent {
        "grok" => &["mcp_servers"],
        "opencode" => &["mcp", "servers"],
        "vscode" => &["servers"],
        _ => &["mcpServers"],
    }
}

pub const NO_PROJECT_SWITCH: &str = "This agent has no project setting that turns a server off.";

pub fn removes_entry(agent: &str) -> bool {
    matches!(agent, "cursor" | "vscode")
}

pub fn home_off_wins(agent: &str) -> bool {
    matches!(agent, "grok" | "opencode" | "antigravity")
}

pub const OFF_COMMAND: &str = "whystack-off";

pub fn off_entry(agent: &str) -> Value {
    match agent {
        "opencode" => json!({ "type": "local", "command": [OFF_COMMAND], "disabled": true }),
        "antigravity" => json!({ "command": OFF_COMMAND, "disabled": true }),
        "grok" => json!({ "command": OFF_COMMAND, "enabled": false }),
        _ => json!({ "enabled": false }),
    }
}

fn saved_trust(agent: &str, home: &Path, dir: &Path) -> Result<Option<bool>, String> {
    let real = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    let (_, saved) = document(&home.join(if agent == "pi" { ".pi/agent/trust.json" } else { GROK_TRUST }))?;
    let read = |d: &Path| {
        let key = d.to_str()?;
        if agent == "pi" { saved[key].as_bool() } else { saved["folders"][key]["trusted"].as_bool() }
    };
    let found = real.ancestors().find_map(read);
    if found.is_none() && agent == "pi" {
        let (_, settings) = document(&home.join(".pi/agent/settings.json"))?;
        return Ok(Some(settings["defaultProjectTrust"] == "always"));
    }
    Ok(found)
}

const GROK_TRUST: &str = ".grok/trusted_folders.toml";

pub fn trust_blocker(agent: &str, home: &Path, dir: &Path) -> Option<String> {
    let name = match agent {
        "grok" => "Grok",
        "pi" => "Pi",
        _ => return None,
    };
    match saved_trust(agent, home, dir) {
        Ok(Some(true)) => None,
        Ok(_) => Some(format!("Trust this project in {name} first.")),
        Err(why) => Some(why),
    }
}

pub fn sign_in_args(agent: &str, act: &str, home: &Path, dir: &Path, name: &str) -> Vec<String> {
    let act = if agent == "opencode" && act == "login" { "auth" } else { act };
    let mut args = vec!["mcp".to_string(), act.to_string(), name.to_string()];
    let local = || settings(agent, dir, true).is_ok_and(|all| all.get(name).is_some_and(|s| s["url"].is_string()));
    if agent == "pi" && dir != home && local() {
        args.push("-l".into());
    }
    args
}

pub fn inherits(home: &Path, name: &str) -> bool {
    [".claude.json", ".cursor/mcp.json"].iter().any(|file| {
        document(&home.join(file)).is_ok_and(|(_, v)| v["mcpServers"].as_object().is_some_and(|m| m.contains_key(name)))
    })
}

pub const GROK_OFF: &str = "disabled_mcp_servers";
pub const COPILOT_OFF: &str = "disabledMcpServers";
pub const COPILOT_HOME: &str = ".copilot/settings.json";
pub const COPILOT_LOCAL: &str = ".github/copilot/settings.local.json";
pub const COPILOT_SHARED: &str = ".github/copilot/settings.json";

pub fn document(path: &Path) -> Result<(String, Value), String> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok((String::new(), json!({}))),
        Err(e) => return Err(format!("Cannot read {}: {e}", path.display())),
    };
    let value = config_text::read(path, &text).or_else(|_| {
        if config_text::is_toml(path) {
            return Err(format!("Invalid TOML in {}.", path.display()));
        }
        serde_json::from_str(&strict_json(&text)).map_err(|_| format!("Invalid JSON in {}.", path.display()))
    })?;
    if !value.is_object() {
        return Err(format!("{} must contain an object.", path.display()));
    }
    Ok((text, value))
}

pub fn editable(path: &Path, text: &str) -> Result<(), String> {
    if !text.is_empty() && !config_text::is_toml(path) && serde_json::from_str::<Value>(text).is_err() {
        return Err(format!("whystack cannot keep comments or trailing commas in {}.", path.display()));
    }
    Ok(())
}

pub fn section<'a>(agent: &str, value: &'a mut Value) -> Result<&'a mut Map<String, Value>, String> {
    let mut at = value;
    for key in server_keys(agent) {
        at = at
            .as_object_mut()
            .ok_or_else(|| format!("Invalid {key} section in the MCP settings."))?
            .entry(*key)
            .or_insert_with(|| json!({}));
    }
    at.as_object_mut().ok_or_else(|| "Invalid MCP settings.".into())
}

pub fn entries(agent: &str, value: &Value) -> Result<Map<String, Value>, String> {
    let mut at = value;
    for key in server_keys(agent) {
        let Some(child) = at.get(key) else { return Ok(Map::new()) };
        if !child.is_object() {
            return Err(format!("Invalid {key} section in the MCP settings."));
        }
        at = child;
    }
    Ok(at.as_object().cloned().unwrap_or_default())
}

pub fn off_list(value: &Value, key: &str) -> Result<Vec<String>, String> {
    let Some(list) = value.get(key) else { return Ok(Vec::new()) };
    serde_json::from_value(list.clone()).map_err(|_| format!("{key} must be a list of names."))
}

pub fn settings(agent: &str, root: &Path, project: bool) -> Result<Map<String, Value>, String> {
    let path = config_path(agent, root, project)?;
    let (_, value) = document(&path)?;
    let mut entries = entries(agent, &value)?;
    let off = match agent {
        "copilot" => {
            let files: &[&str] = if project { &[COPILOT_SHARED, COPILOT_LOCAL] } else { &[COPILOT_HOME] };
            let mut names = Vec::new();
            for rel in files {
                names.extend(off_list(&document(&root.join(rel))?.1, COPILOT_OFF)?);
            }
            names
        }
        "grok" if !project => off_list(&value, GROK_OFF)?,
        _ => Vec::new(),
    };
    for (name, entry) in &mut entries {
        if !entry.is_object() {
            return Err(format!("Invalid MCP settings for {name}."));
        }
        let on = match agent {
            "antigravity" | "opencode" => entry["disabled"] != true,
            "grok" | "pi" => entry["enabled"] != false,
            _ => true,
        };
        let mut server = from_file(agent, entry).unwrap_or_default();
        server.insert("enabled".into(), json!(on && !off.contains(name)));
        *entry = Value::Object(server);
    }
    Ok(entries)
}

pub fn write_blocker(agent: &str, root: &Path, project: bool) -> Result<(), String> {
    let path = config_path(agent, root, project)?;
    let mut paths = Vec::new();
    if agent != "copilot" || !project {
        paths.push(path);
    }
    if agent == "copilot" {
        paths.push(root.join(if project { COPILOT_LOCAL } else { COPILOT_HOME }));
    }
    for path in paths {
        whystack_projects::files::no_link_at(root, &path)?;
        editable(&path, &document(&path)?.0)?;
    }
    Ok(())
}
