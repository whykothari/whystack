use super::*;

pub fn match_connectors(
    servers: &mut [(String, Map<String, Value>)],
    stacked: &[(String, Server, String)],
    owned: &[(&str, Map<String, Value>)],
    switches: &mut HashSet<(String, String)>,
) {
    let urls: Vec<(&str, String, &str)> = stacked
        .iter()
        .filter_map(|(name, server, from)| {
            let url = server.get("url").and_then(Value::as_str)?;
            Some((name.as_str(), crate::mcp_servers::endpoint(url), from.as_str()))
        })
        .collect();
    let claude_urls: Vec<(String, String)> = servers
        .iter()
        .filter_map(|(name, row)| {
            let url = row.get("claude")?.get("endpoint")?.as_str()?;
            Some((name.clone(), url.to_string()))
        })
        .collect();
    let claude_owns = |name: &str| owned.iter().any(|(agent, mine)| *agent == "claude" && mine.contains_key(name));
    for (name, row) in servers.iter_mut() {
        let Some((stack_name, url, from)) = urls
            .iter()
            .find(|(n, u, _)| n != name && claude_urls.iter().any(|(c, cu)| c == name && cu == u))
            .or_else(|| urls.iter().find(|(n, _, _)| n == name))
        else {
            continue;
        };
        if stack_name != name {
            row.entry("stack").or_insert_with(|| json!(from));
            continue;
        }
        let other = claude_urls.iter().find(|(c, cu)| c != name && cu == url);
        let Some((other, _)) = other else { continue };
        if claude_owns(name) {
            continue;
        }
        let off =
            row.get_mut("claude").and_then(Value::as_object_mut).filter(|cell| cell.get("on") == Some(&json!(false)));
        if let Some(cell) = off {
            cell.insert("switch".into(), json!(false));
            cell.insert("why".into(), json!(format!("Claude has it as {other}")));
            switches.remove(&("claude".to_string(), name.clone()));
        }
    }
}

pub fn argv_risk(definition: &Value) -> Option<String> {
    let Some(fields) = definition.as_object() else {
        return Some("the definition is not an object".into());
    };
    let empty = |v: &Value| match v {
        Value::Object(m) => m.is_empty(),
        Value::Array(a) => a.is_empty(),
        Value::Null => true,
        _ => false,
    };
    for (key, value) in fields {
        match key.as_str() {
            "type" => {}
            "url" => {
                if value.as_str().is_none_or(|u| crate::mcp_servers::disk_url(u) != u) {
                    return Some("its URL can hold a key".into());
                }
            }
            "command" if value.is_string() => {}
            "args" | "env" | "headers" if empty(value) => {}
            other => return Some(format!("it has {other}, which can hold a secret")),
        }
    }
    None
}

pub fn server_to_add(agent: &str, name: &str, all: &Map<String, Value>) -> Result<(Server, bool), String> {
    let (from, server) = source_for(agent, name, all, &stack_servers()).ok_or("the page has no copy of this server")?;
    if from != agent && app_managed(&server) {
        return Err(format!("an app on this computer runs {name}, so turn it on in that app"));
    }
    can_add(agent, name, &server)?;
    let secret = server.contains_key("secrets");
    Ok((restore(&from, name, server)?, secret))
}

pub fn run_with_input(spec: &mut Spec, input: &str) -> Result<bool, String> {
    Ok(run_program::run(spec.input(input).limit(TOGGLE_LIMIT))?.ok)
}

pub fn codex_tables(home: &Path) -> toml::Table {
    fs::read_to_string(codex_config(home))
        .ok()
        .and_then(|t| toml::from_str::<toml::Table>(&t).ok())
        .and_then(|mut t| t.remove("mcp_servers"))
        .and_then(|v| v.try_into().ok())
        .unwrap_or_default()
}

pub fn codex_owns(table: Option<&toml::Value>, live: &Value) -> bool {
    let Some(table) = table.and_then(toml::Value::as_table) else {
        return false;
    };
    let same = |key: &str| {
        let mine = table.get(key).and_then(toml::Value::as_str);
        mine.is_some() && mine == live[key].as_str()
    };
    same("url") || same("command")
}

pub fn codex_table(name: &str, server: &Server) -> Result<String, String> {
    if name.contains(['"', '\\', '\n']) {
        return Err(format!("the page cannot write the name {name}"));
    }
    if let Some(why) = codex_only(server) {
        return Err(format!("the page cannot copy it: {why}"));
    }
    let text = |s: &str| Value::String(s.to_string()).to_string();
    let mut lines = vec![format!("[mcp_servers.\"{name}\"]")];
    match server.get("type").and_then(Value::as_str) {
        Some("stdio") => {
            let command = server.get("command").and_then(Value::as_str).ok_or("it has no command")?;
            lines.push(format!("command = {}", text(command)));
            let mut args = Vec::new();
            for arg in server.get("args").and_then(Value::as_array).into_iter().flatten() {
                args.push(text(arg.as_str().ok_or("an argument is not text")?));
            }
            if !args.is_empty() {
                lines.push(format!("args = [{}]", args.join(", ")));
            }
            let mut env = Vec::new();
            for (key, value) in server.get("env").and_then(Value::as_object).into_iter().flatten() {
                let value = value.as_str().ok_or("an env value is not text")?;
                if value.contains("${") {
                    return Err(format!("Codex cannot read the variable in env {key}"));
                }
                env.push(format!("{} = {}", text(key), text(value)));
            }
            if !env.is_empty() {
                lines.push(format!("env = {{ {} }}", env.join(", ")));
            }
        }
        Some("http") => {
            let url = server.get("url").and_then(Value::as_str).ok_or("it has no URL")?;
            lines.push(format!("url = {}", text(url)));
            let mut token = server.get("bearerTokenEnvVar").and_then(Value::as_str);
            for (key, value) in server.get("headers").and_then(Value::as_object).into_iter().flatten() {
                let var = value.as_str().and_then(|v| v.strip_prefix("Bearer ${")).and_then(|v| v.strip_suffix('}'));
                match var {
                    Some(var) if key.eq_ignore_ascii_case("authorization") => token = Some(var),
                    _ => return Err(format!("the page cannot copy the header {key} to Codex")),
                }
            }
            if let Some(var) = token {
                lines.push(format!("bearer_token_env_var = {}", text(var)));
            }
        }
        Some("sse") => return Err("Codex has no SSE servers".into()),
        _ => return Err("the page does not know this kind of server".into()),
    }
    Ok(lines.join("\n") + "\n")
}
