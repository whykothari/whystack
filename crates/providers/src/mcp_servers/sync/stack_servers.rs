use super::*;

fn server_files(root: &Path) -> Vec<(PathBuf, String)> {
    let mut files = Vec::new();
    for group in ["roles", whystack_stack::registry::PLUGINS] {
        let Ok(dirs) = fs::read_dir(root.join(group)) else {
            continue;
        };
        let mut dirs: Vec<PathBuf> = dirs.flatten().map(|d| d.path()).collect();
        if group == "roles" {
            dirs = dirs
                .iter()
                .filter_map(|d| fs::read_dir(d).ok())
                .flat_map(|e| e.flatten().map(|m| m.path()))
                .filter(|m| m.is_dir())
                .collect();
        }
        dirs.sort();
        for dir in dirs {
            let from = format!("{group}/{}", dir.file_name().unwrap_or_default().to_string_lossy());
            files.push((dir.join("mcp.json"), from));
        }
    }
    let registry = whystack_stack::registry::MCP;
    let mut found: Vec<PathBuf> =
        fs::read_dir(root.join(registry)).map(|e| e.flatten().map(|d| d.path()).collect()).unwrap_or_default();
    found.sort();
    for file in found {
        if let Some(stem) = file.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_suffix(".json")) {
            let from = format!("{registry}/{stem}");
            files.push((file, from));
        }
    }
    files
}

pub fn stack_servers() -> Vec<(String, Server, String)> {
    let Ok(root) = stack() else { return Vec::new() };
    let mut out = Vec::new();
    for (file, from) in server_files(&root) {
        if !whystack_stack::repo::is_plain_file(&root, &file) {
            continue;
        }
        let text = fs::read_to_string(&file).unwrap_or_default();
        let value: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        for (name, server) in value["mcpServers"].as_object().into_iter().flatten() {
            if let Some(server) = from_stack(server) {
                out.push((name.clone(), server, from.clone()));
            }
        }
    }
    out
}

fn env_name(key: &str) -> String {
    key.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_uppercase() } else { '_' }).collect()
}

pub fn stack_copy(name: &str) -> Result<Value, String> {
    let all = catalog()?;
    let mut server = AGENTS
        .iter()
        .chain(&READ_ONLY)
        .find_map(|agent| all.get(*agent)?.get(name)?.as_object().cloned())
        .ok_or_else(|| format!("no agent on this computer has an MCP server named {name}"))?;
    let marks = server.remove("secrets").unwrap_or(Value::Null);
    server.remove("kept");
    server.remove("keptWhy");
    if !marks["args"].is_null() || !marks["headersHelper"].is_null() {
        return Err(format!(
            "{name} keeps a secret in its arguments, so the page cannot copy it to the stack; add it with Paste JSON"
        ));
    }
    let mut definition = to_claude(&server)?;
    for field in ["headers", "env"] {
        for (key, value) in definition.get_mut(field).and_then(Value::as_object_mut).into_iter().flatten() {
            if value.as_str() == Some("") {
                *value = json!(format!("${{{}}}", env_name(key)));
            }
        }
    }
    Ok(definition)
}
