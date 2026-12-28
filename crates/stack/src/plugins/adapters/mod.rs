use super::{CLAUDE_MARKETPLACE, CODEX_MARKETPLACE, with_plugin, without_plugin};
use serde_json::Value;
use std::fs;
use std::path::Path;

pub const MANIFESTS: [&str; 2] = ["plugin.json", ".claude-plugin/plugin.json"];

pub fn market_entry(name: &str, source: &str, description: &str, tool: bool) -> (String, String) {
    let quote = |t: &str| Value::String(t.to_string());
    let servers = if tool { ",\n      \"mcpServers\": \"./mcp.json\"" } else { "" };
    let claude = format!(
        "    {{\n      \"name\": {},\n      \"source\": {},\n      \"description\": {},\n      \"strict\": false{servers}\n    }}",
        quote(name),
        quote(source),
        quote(description)
    );
    let codex = format!(
        "    {{\n      \"name\": {},\n      \"source\": {{\n        \"source\": \"local\",\n        \"path\": {}\n      }},\n      \"policy\": {{\n        \"installation\": \"AVAILABLE\",\n        \"authentication\": \"ON_INSTALL\"\n      }},\n      \"category\": \"Productivity\"\n    }}",
        quote(name),
        quote(source)
    );
    (claude, codex)
}

pub fn market_files(stack: &Path, entries: &[(String, String)]) -> Result<Vec<(String, String)>, String> {
    let file = |path: &str, pick: fn(&(String, String)) -> &String| {
        let mut text = fs::read_to_string(stack.join(path)).map_err(|e| format!("cannot read {path}: {e}"))?;
        for entry in entries.iter().map(pick) {
            let name = serde_json::from_str::<Value>(entry).unwrap_or_default()["name"].clone();
            if name.as_str().is_some_and(|n| without_plugin(&text, n).is_ok_and(|t| t.is_some())) {
                return Err(format!("{path} already has a plugin named {}", name.as_str().unwrap_or_default()));
            }
            text = with_plugin(&text, entry)?;
        }
        Ok((path.to_string(), text))
    };
    Ok(vec![file(CLAUDE_MARKETPLACE, |e| &e.0)?, file(CODEX_MARKETPLACE, |e| &e.1)?])
}
