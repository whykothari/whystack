use crate::check_all::Report;
use crate::stack_files::{names_in, read_json};
use crate::text_checks::{is_header_value, is_mcp_url, is_token_name, simple_name};
use serde_json::{Map, Value, json};

pub const MCP_SCHEMA: &str = "https://agent-plugins.org/schemas/1.0.0/mcp.schema.json";

fn strings_only(v: &Value) -> bool {
    v.as_object().is_some_and(|m| m.values().all(Value::is_string))
}

fn has_plugin_path(v: &Value) -> bool {
    match v {
        Value::String(s) => s.contains("${PLUGIN_ROOT}") || s.contains("${PLUGIN_DATA}"),
        Value::Array(a) => a.iter().any(has_plugin_path),
        Value::Object(m) => m.values().any(has_plugin_path),
        _ => false,
    }
}

fn only_keys(m: &Map<String, Value>, allowed: &[&str]) -> bool {
    m.keys().all(|k| allowed.contains(&k.as_str()))
}

pub fn server_ok(name: &str, v: &Value) -> bool {
    if !simple_name(name, "_-") || name == "__proto__" {
        return false;
    }
    let Some(m) = v.as_object() else {
        return false;
    };
    if v.to_string().contains("\\u0000") {
        return false;
    }
    let stdio = m.get("type") == Some(&json!("stdio"))
        && only_keys(m, &["type", "command", "args", "env"])
        && m.get("command").and_then(Value::as_str).is_some_and(|c| simple_name(c, "._-"))
        && m.get("args").is_none_or(|a| a.as_array().is_some_and(|a| a.iter().all(Value::is_string)))
        && m.get("env")
            .is_none_or(|e| strings_only(e) && !(e.get("PLUGIN_ROOT").is_some() || e.get("PLUGIN_DATA").is_some()))
        && !has_plugin_path(v);
    let http = m.get("type") == Some(&json!("streamable-http"))
        && only_keys(m, &["type", "url", "headers"])
        && m.get("url").and_then(Value::as_str).is_some_and(is_mcp_url)
        && m.get("headers").is_none_or(|h| {
            strings_only(h)
                && h.as_object().is_some_and(|h| {
                    h.keys().all(|k| is_token_name(k)) && h.values().all(|v| v.as_str().is_some_and(is_header_value))
                })
        });
    stdio || http
}

pub fn check_mcp_files(r: &mut Report) {
    for role in names_in(&r.stack.root.join("roles")) {
        for mode in names_in(&r.stack.root.join("roles").join(&role)) {
            let file = r.stack.root.join(format!("roles/{role}/{mode}/mcp.json"));
            if file.is_file() {
                r.fail(&file, "move its servers to mcp-registry/<name>.json, and name them in mcp in the config");
            }
        }
    }
    let mut files = Vec::new();
    for name in names_in(&r.stack.root.join("plugin-registry")) {
        let dir = r.stack.root.join("plugin-registry").join(&name);
        if dir.is_dir() {
            files.push((dir.join("mcp.json"), None));
        }
    }
    let registry = r.stack.root.join(crate::registry::MCP);
    for name in names_in(&registry) {
        if let Some(stem) = name.strip_suffix(".json") {
            files.push((registry.join(&name), Some(stem.to_string())));
        }
    }
    for (file, one) in files {
        if !file.is_file() {
            r.fail(&file, "the plugin has no mcp.json");
            continue;
        }
        let shape = read_json(&file).ok().filter(|v| {
            v.as_object().is_some_and(|m| only_keys(m, &["$schema", "mcpServers"]))
                && v["$schema"] == json!(MCP_SCHEMA)
                && v["mcpServers"].is_object()
        });
        let Some(value) = shape else {
            r.fail(&file, "needs one JSON object with only the Agent Plugins MCP $schema and mcpServers");
            continue;
        };
        let servers = value["mcpServers"].as_object().cloned().unwrap_or_default();
        if let Some(stem) = one
            && servers.keys().collect::<Vec<_>>() != [&stem]
        {
            r.fail(&file, "must hold one server, named like the file");
        }
        let bad: Vec<String> = servers
            .iter()
            .filter(|(k, v)| !server_ok(k, v))
            .map(|(k, _)| Value::String(k.clone()).to_string())
            .collect();
        if !bad.is_empty() {
            r.fail(&file, format!("these servers break the MCP rules in bin/whystack check: {}", bad.join(" ")));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_servers() {
        assert!(server_ok("a", &json!({ "type": "stdio", "command": "npx", "args": ["x"] })));
        assert!(!server_ok("a", &json!({ "type": "stdio", "command": "/bin/x" })));
        assert!(!server_ok("a", &json!({ "type": "stdio", "command": "x", "args": ["${PLUGIN_ROOT}/a"] })));
        assert!(server_ok("a", &json!({ "type": "streamable-http", "url": "https://a.com/mcp" })));
        assert!(!server_ok("__proto__", &json!({ "type": "streamable-http", "url": "https://a.com" })));
    }
}
