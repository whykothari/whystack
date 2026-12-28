use super::*;
use crate::mcp_servers::sync::{Server, from_claude, non_empty, plain_name};

fn references(value: &mut Value, target: &str) -> Result<(), String> {
    match value {
        Value::Array(list) => {
            for item in list {
                references(item, target)?;
            }
        }
        Value::Object(map) => {
            for item in map.values_mut() {
                references(item, target)?;
            }
        }
        Value::String(text) => {
            let mut out = String::new();
            let mut rest = text.as_str();
            while let Some(i) = rest.find('{') {
                let (prefix, var) = rest.split_at(i);
                let env = var.starts_with("{env:");
                let Some(before) = prefix.strip_suffix('$').or_else(|| env.then_some(prefix)) else {
                    out.push_str(&rest[..=i]);
                    rest = &rest[i + 1..];
                    continue;
                };
                let (key, tail) = var[1..].split_once('}').ok_or("A variable has no closing brace.")?;
                let key = key.strip_prefix("env:").unwrap_or(key);
                if !plain_name(key) {
                    return Err("This server needs a variable that the other agent cannot read.".into());
                }
                out.push_str(before);
                out.push_str(&match target {
                    "cursor" | "vscode" => format!("${{env:{key}}}"),
                    "opencode" => format!("{{env:{key}}}"),
                    "antigravity" => {
                        return Err("Antigravity has no documented support for environment variables.".into());
                    }
                    _ => format!("${{{key}}}"),
                });
                rest = tail;
            }
            out.push_str(rest);
            *text = out;
        }
        _ => {}
    }
    Ok(())
}

const PRIVATE: [&str; 6] = ["auth", "oauth", "headersHelper", "headers_helper", "bearer_token_file", "envFile"];

pub fn from_file(agent: &str, raw: &Value) -> Option<Server> {
    let mut value = raw.clone();
    if agent == "antigravity" && raw["serverUrl"].is_string() {
        value["url"] = raw["serverUrl"].clone();
    }
    if agent == "opencode" && raw["type"] == "local" {
        let (cmd, args) = raw["command"].as_array()?.split_first()?;
        value["command"] = cmd.clone();
        value["args"] = json!(args);
        value["env"] = raw["environment"].clone();
    }
    let mut server = from_claude(&value)?;
    if let Some(cwd) = raw["cwd"].as_str() {
        server.insert("cwd".into(), json!(cwd));
    }
    if let Some(key) = raw["bearer_token_env_var"].as_str() {
        server.insert("bearerTokenEnvVar".into(), json!(key));
    }
    let mut blocked = PRIVATE.iter().any(|key| raw.get(key).is_some()) || raw.to_string().contains("{file:");
    for (key, value) in &mut server {
        if matches!(key.as_str(), "headers" | "env") && !value.is_null() {
            let map = value.as_object()?;
            if !map.values().all(Value::is_string) {
                return None;
            }
            blocked |= agent == "pi" && map.values().any(|v| v.as_str().is_some_and(|s| s.starts_with('!')));
        }
        blocked |= references(value, "").is_err();
    }
    if blocked {
        server.insert("privateSettings".into(), json!(true));
    }
    if removes_entry(agent) && to_file(agent, &server).as_ref() != Ok(raw) {
        server.insert("nativeAgent".into(), json!(agent));
        server.insert("native".into(), json!(raw.to_string()));
    }
    Some(server)
}

pub fn to_file(agent: &str, server: &Server) -> Result<Value, String> {
    if server.get("nativeAgent").and_then(Value::as_str) == Some(agent) {
        let raw = server.get("native").and_then(Value::as_str).ok_or("The original settings are missing.")?;
        if raw.is_empty() && server.contains_key("secrets") {
            return Ok(json!({}));
        }
        return serde_json::from_str(raw).map_err(|_| "The saved server is invalid.".into());
    }
    if server.contains_key("privateSettings")
        || server.get("definition").is_some_and(|d| d.get("headersHelper").is_some() || d.get("oauth").is_some())
    {
        return Err("This server needs settings that belong to its original agent.".into());
    }
    let get = |k: &str| server.get(k).filter(|v| non_empty(v)).cloned();
    let mut out = match server.get("type").and_then(Value::as_str) {
        Some("stdio") => {
            let cmd = get("command").filter(Value::is_string).ok_or("This server has no command.")?;
            let args = get("args").unwrap_or(json!([]));
            let mut env = get("env").unwrap_or(json!({}));
            if !args.as_array().is_some_and(|a| a.iter().all(Value::is_string)) || !env.is_object() {
                return Err("This server has invalid arguments or environment settings.".into());
            }
            if let Some(vars) = get("envVars") {
                for var in vars.as_array().ok_or("Invalid environment variables.")? {
                    let key = var.as_str().ok_or("Invalid variable name.")?;
                    env[key] = json!(format!("${{{key}}}"));
                }
            }
            let mut local = json!({"command":cmd});
            if non_empty(&env) || agent == "copilot" {
                local["env"] = env.clone();
            }
            if non_empty(&args) || agent == "copilot" {
                local["args"] = args.clone();
            }
            match agent {
                "opencode" => {
                    let mut command = vec![cmd];
                    command.extend(args.as_array().into_iter().flatten().cloned());
                    local = json!({"type":"local","command":command,"environment":env});
                }
                "vscode" => local["type"] = json!("stdio"),
                "copilot" => local["type"] = json!("local"),
                _ => {}
            }
            if let Some(cwd) = get("cwd") {
                if !matches!(agent, "antigravity" | "pi" | "grok" | "vscode" | "cursor") {
                    return Err("This agent cannot set the server's working folder.".into());
                }
                local["cwd"] = cwd;
            }
            local
        }
        Some(kind @ ("http" | "sse")) => {
            if kind == "sse" && !matches!(agent, "cursor" | "vscode") {
                return Err("This agent cannot use the saved SSE transport.".into());
            }
            let url = get("url").filter(Value::is_string).ok_or("This server has no URL.")?;
            let mut remote = match agent {
                "antigravity" => json!({"serverUrl":url}),
                "opencode" => json!({"type":"remote","url":url}),
                "copilot" | "vscode" => json!({"type":kind,"url":url}),
                "cursor" if kind == "sse" => json!({"type":kind,"url":url}),
                _ => json!({"url":url}),
            };
            let mut headers = get("headers").unwrap_or(json!({}));
            if !headers.is_object() {
                return Err("Invalid server headers.".into());
            }
            if let Some(vars) = get("envHeaders") {
                for (name, var) in vars.as_object().ok_or("Invalid header variables.")? {
                    let key = var.as_str().ok_or("Invalid header variable.")?;
                    headers[name] = json!(format!("${{{key}}}"));
                }
            }
            if let Some(key) = server.get("bearerTokenEnvVar").and_then(Value::as_str) {
                headers["Authorization"] = json!(format!("Bearer ${{{key}}}"));
            }
            if non_empty(&headers) {
                remote["headers"] = headers;
            }
            remote
        }
        _ => return Err("The page cannot copy this kind of server.".into()),
    };
    if agent == "copilot" {
        out["tools"] = json!(["*"]);
    }
    for field in ["env", "headers", "environment"] {
        for value in out[field].as_object().into_iter().flatten().map(|(_, v)| v) {
            let text = value.as_str().ok_or("A server setting is not text.")?;
            if agent == "pi" && text.starts_with('!') {
                return Err("Pi would run a setting as a shell command.".into());
            }
        }
    }
    references(&mut out, agent)?;
    Ok(out)
}

#[cfg(test)]
mod tests;
