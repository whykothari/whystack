use super::*;

pub const MCP_SCHEMA: &str = "https://agent-plugins.org/schemas/1.0.0/mcp.schema.json";

fn list(picked: &Value, key: &str) -> Vec<String> {
    match picked.get(key) {
        None => Vec::new(),
        Some(Value::Array(items)) if items.iter().all(Value::is_string) => strings(&picked[key]),
        Some(_) => vec!["(not a list of names)".to_string()],
    }
}

fn is_plugin_ref(text: &str) -> bool {
    let ok = |s: &str| simple_name(s, "._-");
    text.split_once('@').is_some_and(|(a, b)| ok(a) && ok(b))
}

pub fn check_picks(r: &mut Report) {
    let core_servers: Vec<String> = r
        .stack
        .role_mcp("core", Some(&[]))
        .ok()
        .and_then(|v| v.as_object().map(|m| m.keys().cloned().collect()))
        .unwrap_or_default();
    for role in r.stack.roles().into_iter().filter(|r| r != "core") {
        let own = r
            .stack
            .root
            .join(format!("roles/{role}/config/{role}.toml"));
        if !own.is_file() {
            continue;
        }
        let offer = toml_json(&own)
            .map(|v| strings(&v["plugins"]))
            .unwrap_or_default();
        let dir = r.stack.root.join(format!("roles/{role}/config"));
        for name in names_in(&dir).into_iter().filter(|n| n.ends_with(".toml")) {
            let file = dir.join(&name);
            let Ok(picked) = toml_json(&file) else {
                r.fail(&file, "is not valid TOML");
                continue;
            };
            let mut bad = Vec::new();
            if picked.get("tools").is_some() {
                bad.push(
                    "tools (gone: a mode gets each tool in inherit, as the role plugin needs them)"
                        .to_string(),
                );
            }
            for s in list(&picked, "mcp")
                .into_iter()
                .filter(|s| !core_servers.contains(s))
            {
                bad.push(format!("MCP server {s} (mcp picks core servers only)"));
            }
            let plugins = list(&picked, "plugins");
            if file == own {
                for p in plugins.into_iter().filter(|p| !is_plugin_ref(p)) {
                    bad.push(format!("plugin {p} (use name@marketplace)"));
                }
            } else {
                for p in plugins.into_iter().filter(|p| !offer.contains(p)) {
                    bad.push(format!("plugin {p}"));
                }
            }
            if !bad.is_empty() {
                r.fail(
                    &file,
                    format!(
                        "picks names that role {role} does not offer: {}",
                        bad.join(", ")
                    ),
                );
            }
        }
    }
}

pub fn check_stack_file(r: &mut Report) {
    let file = r.stack.stack_file();
    if toml_json(&file).is_err() {
        r.fail(&file, "is not valid TOML");
    }
    let text = fs::read_to_string(&file).unwrap_or_default();
    if text.contains("/Users/") || text.contains("/home/") {
        r.fail(&file, "holds a device path; use ~/ instead");
    }
    let mut files = vec![file];
    for role in r.stack.roles() {
        let dir = r.stack.root.join(format!("roles/{role}/config"));
        files.extend(
            names_in(&dir)
                .into_iter()
                .filter(|n| n.ends_with(".toml"))
                .map(|n| dir.join(n)),
        );
    }
    for file in files.into_iter().filter(|f| f.is_file()) {
        let Ok(value) = toml_json(&file) else {
            continue;
        };
        let bad: Vec<String> = value["network"]["allow"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|v| !v.as_str().is_some_and(is_domain))
            .map(Value::to_string)
            .collect();
        if !bad.is_empty() {
            r.fail(
                &file,
                format!(
                    "these network.allow entries are not domains: {}",
                    bad.join(" ")
                ),
            );
        }
    }
}

fn strings_only(v: &Value) -> bool {
    v.as_object()
        .is_some_and(|m| m.values().all(Value::is_string))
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
        && m.get("command")
            .and_then(Value::as_str)
            .is_some_and(|c| simple_name(c, "._-"))
        && m.get("args")
            .is_none_or(|a| a.as_array().is_some_and(|a| a.iter().all(Value::is_string)))
        && m.get("env").is_none_or(|e| {
            strings_only(e) && !(e.get("PLUGIN_ROOT").is_some() || e.get("PLUGIN_DATA").is_some())
        })
        && !has_plugin_path(v);
    let http = m.get("type") == Some(&json!("streamable-http"))
        && only_keys(m, &["type", "url", "headers"])
        && m.get("url").and_then(Value::as_str).is_some_and(is_mcp_url)
        && m.get("headers").is_none_or(|h| {
            strings_only(h)
                && h.as_object().is_some_and(|h| {
                    h.keys().all(|k| is_token_name(k))
                        && h.values().all(|v| v.as_str().is_some_and(is_header_value))
                })
        });
    stdio || http
}

pub fn check_mcp_files(r: &mut Report) {
    let core_servers: Vec<String> = read_json(&r.stack.root.join("roles/core/mcp.json"))
        .ok()
        .and_then(|v| {
            v["mcpServers"]
                .as_object()
                .map(|m| m.keys().cloned().collect())
        })
        .unwrap_or_default();
    let mut plugins = Vec::new();
    for kind in ["roles", "tools"] {
        for name in names_in(&r.stack.root.join(kind)) {
            let dir = r.stack.root.join(kind).join(&name);
            if dir.is_dir() {
                plugins.push((kind == "roles" && name == "core", dir));
            }
        }
    }
    for (is_core, dir) in plugins {
        let file = dir.join("mcp.json");
        if !file.is_file() {
            r.fail(&file, "the plugin has no mcp.json");
            continue;
        }
        let shape = read_json(&file).ok().filter(|v| {
            v.as_object()
                .is_some_and(|m| only_keys(m, &["$schema", "mcpServers"]))
                && v["$schema"] == json!(MCP_SCHEMA)
                && v["mcpServers"].is_object()
        });
        let Some(value) = shape else {
            r.fail(
                &file,
                "needs one JSON object with only the Agent Plugins MCP $schema and mcpServers",
            );
            continue;
        };
        let servers = value["mcpServers"].as_object().cloned().unwrap_or_default();
        let bad: Vec<String> = servers
            .iter()
            .filter(|(k, v)| !server_ok(k, v))
            .map(|(k, _)| Value::String(k.clone()).to_string())
            .collect();
        if !bad.is_empty() {
            r.fail(
                &file,
                format!(
                    "these servers break the MCP rules in bin/whystack check: {}",
                    bad.join(" ")
                ),
            );
        }
        if is_core {
            continue;
        }
        let dup: Vec<String> = servers
            .keys()
            .filter(|k| core_servers.contains(k))
            .map(|k| Value::String(k.clone()).to_string())
            .collect();
        if !dup.is_empty() {
            r.fail(
                &file,
                format!(
                    "these servers are already in roles/core/mcp.json, which every role gets: {}",
                    dup.join(" ")
                ),
            );
        }
    }
}
