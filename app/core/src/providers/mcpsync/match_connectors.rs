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
            Some((name.as_str(), crate::mcp::endpoint(url), from.as_str()))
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

pub fn toggle_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    if value["dir"] != "~" {
        return Err("the page turns servers on and off only for your user".into());
    }
    let agent = value["agent"]
        .as_str()
        .ok_or("agent is missing")?
        .to_string();
    let name = value["name"].as_str().ok_or("name is missing")?.to_string();
    let on = value["on"].as_bool().ok_or("on is missing")?;
    if !AGENTS.contains(&agent.as_str()) {
        return Err(format!(
            "the page cannot turn servers on and off in {agent}"
        ));
    }
    crate::connected::require(&agent)?;
    let listed = SWITCHES
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .as_ref()
        .is_some_and(|s| s.contains(&(agent.clone(), name.clone())));
    if name.starts_with('-') || !listed {
        return Err(format!(
            "{agent} has no switch for {name} here; check again first"
        ));
    }
    let home = home().ok_or("cannot find your home folder")?;
    let _lock = TOGGLE.lock().unwrap_or_else(|p| p.into_inner());
    set_keychain_save_failed(false);
    let all = catalog()?;
    let live = own(&agent, &home);
    let mine = live.get(&name).and_then(Value::as_object);
    if agent == "codex" {
        if let Some(server) = mine {
            if !on && let Some(why) = off_blocker(&agent, &name, server, None) {
                return Err(format!("The page does not turn {name} off: {why}."));
            }
            codex_enable(&home, &name, on)?;
        } else if on {
            let (server, _) = server_to_add(&agent, &name, &all)?;
            codex_add(&home, &name, &server)?;
        } else {
            return Err(format!("Codex has no server named {name}"));
        }
        return Ok(json!({ "ok": true }).to_string());
    }
    let bin =
        find_bin(&agent).ok_or_else(|| format!("cannot find the {agent} CLI on this computer"))?;
    let mut command = Command::new(bin);
    command.current_dir(&home);
    let ok = if on {
        let (server, secret) = server_to_add(&agent, &name, &all)?;
        let definition = to_claude(&server)?;
        let json = definition.to_string();
        command.args(["mcp", "add-json", "--scope", "user", &name, "-"]);
        if run_with_input(&mut command, &json)? {
            true
        } else if secret {
            return Err(format!(
                "claude mcp add-json did not take the definition of {name} on stdin. Claude refuses that when whystack ui runs inside a Claude Code session, \
                 and the page never puts its secrets in arguments. Start whystack ui from a terminal, then turn it on again."
            ));
        } else if let Some(why) = argv_risk(&definition) {
            return Err(format!(
                "claude mcp add-json did not take the definition of {name} on stdin, and the page does not put it in arguments, \
                 which other accounts can see, because {why}. Start whystack ui from a terminal, then turn it on again."
            ));
        } else {
            let mut command = Command::new(find_bin(&agent).ok_or("cannot find the claude CLI")?);
            command
                .current_dir(&home)
                .args(["mcp", "add-json", "--scope", "user", &name, &json]);
            run_capped_all(&mut command, TOGGLE_LIMIT)?.0
        }
    } else {
        let Some(server) = mine else {
            return Err(format!(
                "The page does not turn {name} off: Claude does not keep it in your user settings."
            ));
        };
        let mut all = all;
        let before = all.get(&agent).and_then(|m| m.get(&name)).cloned();
        let copy = Value::Object(redact(&agent, &name, server.clone(), before.as_ref()));
        all.entry(agent.clone())
            .or_insert_with(|| json!({}))
            .as_object_mut()
            .ok_or("the saved copies are not valid")?
            .insert(name.clone(), copy.clone());
        let saved = save_catalog(&all);
        let blocked = off_blocker(&agent, &name, server, saved.then_some(&copy));
        if let Some(why) = blocked {
            return Err(format!("The page does not turn {name} off: {why}."));
        }
        if !keychain_holds(&agent, &name, server) {
            return Err(format!(
                "The page does not turn {name} off: the Keychain does not hold its secrets now, so the page could not turn it on again."
            ));
        }
        command.args(["mcp", "remove", "--scope", "user", &name]);
        run_capped_all(&mut command, TOGGLE_LIMIT)?.0
    };
    if !ok {
        return Err(format!(
            "claude mcp {} {name} failed",
            if on { "add-json" } else { "remove" }
        ));
    }
    Ok(json!({ "ok": true }).to_string())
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
                if value.as_str().is_none_or(|u| crate::mcp::disk_url(u) != u) {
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

pub fn run_with_input(command: &mut Command, input: &str) -> Result<bool, String> {
    use std::io::Write;
    if input.len() > MAX_STDIN {
        return Err(format!(
            "the definition is {} bytes, more than the {MAX_STDIN} that the page gives a command on stdin",
            input.len()
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot start the command: {e}"))?;
    let group = child.id();
    let start = Instant::now();
    let writer = child.stdin.take().map(|mut stdin| {
        let input = input.to_string();
        std::thread::spawn(move || stdin.write_all(input.as_bytes()))
    });
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                crate::keychain::kill_group(group);
                if let Some(w) = writer {
                    let _ = w.join();
                }
                return Ok(status.success());
            }
            Ok(None) if start.elapsed() < TOGGLE_LIMIT => {
                std::thread::sleep(Duration::from_millis(50))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                crate::keychain::kill_group(group);
                return Err("the command took too long".into());
            }
        }
    }
}

pub fn codex_config(home: &Path) -> PathBuf {
    home.join(".codex/config.toml")
}

pub fn codex_enable(home: &Path, name: &str, on: bool) -> Result<(), String> {
    let path = codex_config(home);
    let _lock = crate::toolplugins::config_lock();
    let text = crate::toolplugins::read_config(&path)?;
    let parsed: toml::Table = toml::from_str(&text)
        .map_err(|e| format!("~/.codex/config.toml is not valid TOML: {e}"))?;
    let has = parsed
        .get("mcp_servers")
        .and_then(|t| t.get(name))
        .is_some_and(toml::Value::is_table);
    if !has {
        return Err(format!(
            "Codex keeps {name} outside ~/.codex/config.toml, so the page cannot change it"
        ));
    }
    let value = (!on).then_some(json!(false));
    crate::toolplugins::edit_toml_locked(&path, "mcp_servers", name, "enabled", value)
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
