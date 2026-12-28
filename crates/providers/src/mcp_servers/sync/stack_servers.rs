use super::*;
use crate::mcp_servers::public_registry::env_name;
use whystack_stack::registry::PLUGINS;

fn server_files(root: &Path) -> Vec<(PathBuf, String)> {
    let mut names: Vec<_> =
        fs::read_dir(root.join(PLUGINS)).into_iter().flatten().flatten().map(|d| d.file_name()).collect();
    names.sort();
    names
        .iter()
        .map(|name| (root.join(PLUGINS).join(name).join("mcp.json"), format!("{PLUGINS}/{}", name.to_string_lossy())))
        .collect()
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
