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
    let claude_owns = |name: &str| {
        owned
            .iter()
            .any(|(agent, mine)| *agent == "claude" && mine.contains_key(name))
    };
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
        let off = row
            .get_mut("claude")
            .and_then(Value::as_object_mut)
            .filter(|cell| cell.get("on") == Some(&json!(false)));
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

pub fn server_to_add(
    agent: &str,
    name: &str,
    all: &Map<String, Value>,
) -> Result<(Server, bool), String> {
    let (from, server) = source_for(agent, name, all, &stack_servers())
        .ok_or("the page has no copy of this server")?;
    if from != agent && app_managed(&server) {
        return Err(format!(
            "an app on this computer runs {name}, so turn it on in that app"
        ));
    }
    let secret = server.contains_key("secrets");
    Ok((restore(&from, name, server)?, secret))
}

pub const MAX_STDIN: usize = 16 * 1024;

pub fn run_with_input(spec: &mut Spec, input: &str) -> Result<bool, String> {
    if input.len() > MAX_STDIN {
        return Err(format!(
            "the definition is {} bytes, more than the {MAX_STDIN} that the page gives a command on stdin",
            input.len()
        ));
    }
    match run_program::run(spec.input(input).limit(TOGGLE_LIMIT)) {
        Ok(out) => Ok(out.ok),
        Err(run_program::Error::Limit(_)) => Err("the command took too long".into()),
        Err(e) => Err(e.into()),
    }
}

pub fn codex_config(home: &Path) -> PathBuf {
    home.join(".codex/config.toml")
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
    let args = to_codex(name, server)?;
    let text = |s: &str| Value::String(s.to_string()).to_string();
    let mut lines = vec![format!("[mcp_servers.\"{name}\"]")];
    let mut env = Vec::new();
    let mut rest = args.iter().skip(3);
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--env" => {
                let pair = rest.next().ok_or("an env value is missing")?;
                let (key, value) = pair.split_once('=').ok_or("an env value has no =")?;
                env.push(format!("{} = {}", text(key), text(value)));
            }
            "--url" => lines.push(format!(
                "url = {}",
                text(rest.next().ok_or("the URL is missing")?)
            )),
            "--bearer-token-env-var" => lines.push(format!(
                "bearer_token_env_var = {}",
                text(rest.next().ok_or("the variable is missing")?)
            )),
            "--" => {
                lines.push(format!(
                    "command = {}",
                    text(rest.next().ok_or("the command is missing")?)
                ));
                let list: Vec<String> = rest.by_ref().map(|a| text(a)).collect();
                if !list.is_empty() {
                    lines.push(format!("args = [{}]", list.join(", ")));
                }
            }
            other => return Err(format!("the page cannot write the option {other}")),
        }
    }
    if !env.is_empty() {
        lines.push(format!("env = {{ {} }}", env.join(", ")));
    }
    Ok(lines.join("\n") + "\n")
}
