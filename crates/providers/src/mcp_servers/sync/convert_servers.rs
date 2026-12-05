use super::*;

pub const AGENTS: [&str; 2] = ["claude", "codex"];

pub const TOGGLE_LIMIT: Duration = Duration::from_secs(30);

pub static SWITCHES: Mutex<Option<HashSet<(String, String)>>> = Mutex::new(None);

pub static CODEX: Mutex<Option<Vec<Value>>> = Mutex::new(None);

pub const SECRETS: &str = "whystack-ui-mcp-secrets";

pub static STORED: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

pub static TOGGLE: Mutex<()> = Mutex::new(());

#[cfg(not(test))]
pub static KEYCHAIN_SAVE_FAILED: AtomicBool = AtomicBool::new(false);

#[cfg(test)]
thread_local! {
    static KEYCHAIN_SAVE_FAILED_TEST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn keychain_save_failed() -> bool {
    #[cfg(test)]
    return KEYCHAIN_SAVE_FAILED_TEST.with(|c| c.get());
    #[cfg(not(test))]
    KEYCHAIN_SAVE_FAILED.load(Ordering::Relaxed)
}

pub fn set_keychain_save_failed(failed: bool) {
    #[cfg(test)]
    KEYCHAIN_SAVE_FAILED_TEST.with(|c| c.set(failed));
    #[cfg(not(test))]
    KEYCHAIN_SAVE_FAILED.store(failed, Ordering::Relaxed);
}

pub fn keep_codex(list: Vec<Value>) {
    *CODEX.lock().unwrap_or_else(|p| p.into_inner()) = Some(list);
}

pub type Server = Map<String, Value>;

pub fn from_claude(value: &Value) -> Option<Server> {
    let mut out = Map::new();
    if let Some(command) = value["command"].as_str() {
        out.insert("type".into(), json!("stdio"));
        out.insert("command".into(), json!(command));
        out.insert("args".into(), value["args"].clone());
        out.insert("env".into(), value["env"].clone());
    } else {
        let url = value["url"].as_str()?;
        let kind = match value["type"].as_str() {
            Some("sse") => "sse",
            Some("ws") => return None,
            _ => "http",
        };
        out.insert("type".into(), json!(kind));
        out.insert("url".into(), json!(url));
        out.insert("headers".into(), value["headers"].clone());
    }
    Some(out)
}

pub fn from_claude_own(value: &Value) -> Option<Server> {
    let mut out = from_claude(value)?;
    out.insert("definition".into(), value.clone());
    Some(out)
}

pub fn from_codex(server: &Value) -> Option<Server> {
    let t = &server["transport"];
    let mut out = Map::new();
    match t["type"].as_str()? {
        "stdio" => {
            out.insert("type".into(), json!("stdio"));
            out.insert("command".into(), t["command"].clone());
            out.insert("args".into(), t["args"].clone());
            out.insert("env".into(), t["env"].clone());
            out.insert("envVars".into(), t["env_vars"].clone());
            out.insert("cwd".into(), t["cwd"].clone());
        }
        _ => {
            out.insert("type".into(), json!("http"));
            out.insert("url".into(), t["url"].clone());
            out.insert("headers".into(), t["http_headers"].clone());
            out.insert(
                "bearerTokenEnvVar".into(),
                t["bearer_token_env_var"].clone(),
            );
            out.insert("envHeaders".into(), t["env_http_headers"].clone());
        }
    }
    Some(out)
}

pub fn from_stack(value: &Value) -> Option<Server> {
    match value["type"].as_str() {
        Some("stdio") => from_claude(value),
        Some("streamable-http") => {
            let mut out = Map::new();
            out.insert("type".into(), json!("http"));
            out.insert("url".into(), json!(value["url"].as_str()?));
            out.insert("headers".into(), value["headers"].clone());
            Some(out)
        }
        _ => None,
    }
}

pub fn non_empty(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

pub fn codex_only(server: &Server) -> Option<&'static str> {
    if Value::Object(server.clone())
        .to_string()
        .contains("${input:")
    {
        return Some("it asks VS Code for an input");
    }
    if server.get("cwd").is_some_and(non_empty) {
        return Some("it starts in a folder of the Codex app");
    }
    if server.get("envVars").is_some_and(non_empty)
        || server.get("envHeaders").is_some_and(non_empty)
    {
        return Some("it reads variables from the Codex process");
    }
    None
}

pub fn to_claude(server: &Server) -> Result<Value, String> {
    if let Some(why) = codex_only(server) {
        return Err(format!("Claude cannot run it: {why}"));
    }
    if let Some(definition) = server.get("definition").filter(|d| d.is_object()) {
        return Ok(definition.clone());
    }
    let get = |key: &str| server.get(key).cloned().unwrap_or(Value::Null);
    let mut out = Map::new();
    match server.get("type").and_then(Value::as_str) {
        Some("stdio") => {
            out.insert("type".into(), json!("stdio"));
            out.insert("command".into(), get("command"));
            for key in ["args", "env"] {
                if non_empty(&get(key)) {
                    out.insert(key.into(), get(key));
                }
            }
        }
        Some(kind @ ("http" | "sse")) => {
            out.insert("type".into(), json!(kind));
            out.insert("url".into(), get("url"));
            let mut headers = get("headers").as_object().cloned().unwrap_or_default();
            if let Some(var) = server.get("bearerTokenEnvVar").and_then(Value::as_str) {
                headers.insert("Authorization".into(), json!(format!("Bearer ${{{var}}}")));
            }
            if !headers.is_empty() {
                out.insert("headers".into(), Value::Object(headers));
            }
        }
        _ => return Err("the page does not know this kind of server".into()),
    }
    Ok(Value::Object(out))
}

pub fn to_codex(name: &str, server: &Server) -> Result<Vec<String>, String> {
    if let Some(why) = codex_only(server) {
        return Err(format!("the page cannot copy it: {why}"));
    }
    let mut args = vec!["mcp".to_string(), "add".to_string(), name.to_string()];
    match server.get("type").and_then(Value::as_str) {
        Some("stdio") => {
            let command = server
                .get("command")
                .and_then(Value::as_str)
                .ok_or("it has no command")?;
            if let Some(env) = server.get("env").and_then(Value::as_object) {
                for (key, value) in env {
                    let value = value.as_str().ok_or("an env value is not text")?;
                    if value.contains("${") {
                        return Err(format!("Codex cannot read the variable in env {key}"));
                    }
                    args.push("--env".into());
                    args.push(format!("{key}={value}"));
                }
            }
            args.push("--".into());
            args.push(command.to_string());
            for arg in server
                .get("args")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                args.push(arg.as_str().ok_or("an argument is not text")?.to_string());
            }
        }
        Some("http") => {
            let url = server
                .get("url")
                .and_then(Value::as_str)
                .ok_or("it has no URL")?;
            args.push("--url".into());
            args.push(url.to_string());
            let headers = server
                .get("headers")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            let mut token = server
                .get("bearerTokenEnvVar")
                .and_then(Value::as_str)
                .map(str::to_string);
            for (key, value) in &headers {
                let var = value
                    .as_str()
                    .and_then(|v| v.strip_prefix("Bearer ${"))
                    .and_then(|v| v.strip_suffix('}'));
                match var {
                    Some(var) if key.eq_ignore_ascii_case("authorization") => {
                        token = Some(var.to_string())
                    }
                    _ => return Err(format!("codex mcp add cannot set the header {key}")),
                }
            }
            if let Some(var) = token {
                args.push("--bearer-token-env-var".into());
                args.push(var);
            }
        }
        Some("sse") => return Err("Codex has no SSE servers".into()),
        _ => return Err("the page does not know this kind of server".into()),
    }
    Ok(args)
}

pub const READ_ONLY: [&str; 3] = ["vscode", "cursor", "copilot"];

pub fn own(agent: &str, home: &Path) -> Map<String, Value> {
    let mut out = Map::new();
    match agent {
        "vscode" | "cursor" | "copilot" => {
            let (files, key) = crate::mcp_servers::config_files(agent, home, home);
            for file in files {
                let text = fs::read_to_string(&file).unwrap_or_default();
                let value: Value =
                    serde_json::from_str(&crate::mcp_servers::strict_json(&text)).unwrap_or(Value::Null);
                for (name, server) in value[key].as_object().into_iter().flatten() {
                    if let Some(server) = from_claude(server) {
                        out.insert(name.clone(), Value::Object(server));
                    }
                }
            }
        }
        "claude" => {
            let text = fs::read_to_string(home.join(".claude.json")).unwrap_or_default();
            let value: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            for (name, server) in value["mcpServers"].as_object().into_iter().flatten() {
                if let Some(server) = from_claude_own(server) {
                    out.insert(name.clone(), Value::Object(server));
                }
            }
        }
        "codex" => {
            let list = CODEX
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .clone()
                .unwrap_or_default();
            for entry in list {
                if let (Some(name), Some(mut server)) = (entry["name"].as_str(), from_codex(&entry))
                {
                    server.insert("enabled".into(), json!(entry["enabled"] != false));
                    out.insert(name.to_string(), Value::Object(server));
                }
            }
        }
        _ => {}
    }
    out
}

pub fn stack_servers() -> Vec<(String, Server, String)> {
    let Ok(root) = stack() else { return Vec::new() };
    let mut out = Vec::new();
    for group in ["roles", "tools"] {
        let Ok(dirs) = fs::read_dir(root.join(group)) else {
            continue;
        };
        let mut dirs: Vec<PathBuf> = dirs.flatten().map(|d| d.path()).collect();
        dirs.sort();
        for dir in dirs {
            let file = dir.join("mcp.json");
            if !whystack_stack::repo::is_plain_file(&root, &file) {
                continue;
            }
            let text = fs::read_to_string(&file).unwrap_or_default();
            let value: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            let from = format!(
                "{group}/{}",
                dir.file_name().unwrap_or_default().to_string_lossy()
            );
            for (name, server) in value["mcpServers"].as_object().into_iter().flatten() {
                if let Some(server) = from_stack(server) {
                    out.push((name.clone(), server, from.clone()));
                }
            }
        }
    }
    out
}

pub fn catalog_file() -> Result<PathBuf, String> {
    Ok(state_dir()?.join("mcp-servers.json"))
}

pub fn catalog() -> Result<Map<String, Value>, String> {
    let file = catalog_file()?;
    let text = match fs::read_to_string(&file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Map::new()),
        Err(e) => return Err(format!("cannot read the saved copies of MCP servers: {e}")),
    };
    match serde_json::from_str::<Value>(&text) {
        Ok(Value::Object(all)) => Ok(all),
        _ => Err("the saved copies of MCP servers are not valid JSON, so the page changes nothing; fix or remove the file mcp-servers.json in the whystack state folder".into()),
    }
}
