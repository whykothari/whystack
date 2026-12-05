use super::*;

pub fn url_host(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let host = match host.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or(""),
        None => host.split(':').next().unwrap_or(""),
    };
    host.to_ascii_lowercase()
}

pub fn is_local_host(host: &str) -> bool {
    host == "localhost"
        || host.ends_with(".localhost")
        || host == "::1"
        || host == "0.0.0.0"
        || host.starts_with("127.")
}

pub fn save_catalog(all: &Map<String, Value>) -> bool {
    let Ok(file) = catalog_file() else {
        return false;
    };
    if let Some(dir) = file.parent() {
        let _ = fs::create_dir_all(dir);
    }
    whystack_base::safe_write::write(&file, Value::Object(all.clone()).to_string(), Some(0o600)).is_ok()
}

pub fn off_blocker(agent: &str, name: &str, live: &Server, copy: Option<&Value>) -> Option<String> {
    if app_managed(live) {
        return Some("an app on this computer runs it, so turn it off in that app".into());
    }
    if agent == "codex" {
        return None;
    }
    if may_be_signed_in(live) {
        return Some("Claude may keep a sign-in for it, and claude mcp remove deletes that sign-in, so you would have to sign in again. Remove it with claude mcp remove if you mean to".into());
    }
    if live
        .get("definition")
        .is_some_and(|d| d["oauth"]["clientId"].is_string())
    {
        return Some("it signs in with an OAuth client of its own, and turning it off would delete the client secret that Claude keeps, so remove it with claude mcp remove if you mean to".into());
    }
    let Some(copy) = copy.and_then(Value::as_object) else {
        return Some(
            "the page could not save a copy of it, so it could not turn it on again".into(),
        );
    };
    if app_managed(copy) {
        return Some("an app on this computer runs it, so turn it off in that app".into());
    }
    if let Err(why) = can_add(agent, name, copy) {
        return Some(format!("the page could not turn it on again: {why}"));
    }
    if let Err(why) = claude_stdin() {
        let risk = match to_claude(copy) {
            Ok(definition) => argv_risk(&definition),
            Err(e) => Some(e),
        };
        if copy.contains_key("secrets") || risk.is_some() {
            return Some(format!(
                "the page could not turn it on again here, as it needs stdin: {why}"
            ));
        }
    }
    None
}

pub const AUTH_HEADERS: [&str; 1] = ["authorization"];

pub fn may_be_signed_in(live: &Server) -> bool {
    let remote = matches!(
        live.get("type").and_then(Value::as_str),
        Some("http" | "sse")
    );
    let header_auth = |v: Option<&Value>| {
        v.and_then(Value::as_object).is_some_and(|h| {
            h.keys().any(|k| {
                let k = k.to_ascii_lowercase();
                AUTH_HEADERS.contains(&k.as_str())
            })
        })
    };
    let own_auth = header_auth(live.get("headers"))
        || header_auth(live.get("definition").and_then(|d| d.get("headers")));
    remote && !own_auth
}

pub const CLAUDE_STDIN: [u64; 3] = [2, 1, 327];

pub fn child_session(var: Option<std::ffi::OsString>) -> Result<(), String> {
    match var {
        Some(_) => Err("whystack ui runs as a child of a Claude Code session, where Claude does not read a definition on stdin. Start whystack ui from a terminal".into()),
        None => Ok(()),
    }
}

pub fn claude_stdin() -> Result<(), String> {
    child_session(std::env::var_os("CLAUDE_CODE_CHILD_SESSION"))?;
    static VERSION: Mutex<Option<Vec<u64>>> = Mutex::new(None);
    let mut cached = VERSION.lock().unwrap_or_else(|p| p.into_inner());
    if cached.is_none() {
        let bin = find_bin("claude").ok_or("cannot find the claude CLI")?;
        let mut command = Spec::new(bin);
        command.arg("--version");
        let (_, out) = run_capped_all(&mut command, Duration::from_secs(10))?;
        *cached = Some(claude_version(&out));
    }
    let version = cached.clone().unwrap_or_default();
    if version.as_slice() >= CLAUDE_STDIN.as_slice() {
        Ok(())
    } else {
        Err(format!(
            "claude {} cannot read a definition on stdin; update it to {} or later",
            version
                .iter()
                .map(u64::to_string)
                .collect::<Vec<_>>()
                .join("."),
            CLAUDE_STDIN.map(|n| n.to_string()).join(".")
        ))
    }
}

pub fn claude_version(text: &str) -> Vec<u64> {
    text.split_whitespace()
        .next()
        .unwrap_or("")
        .split('.')
        .map_while(|part| part.parse().ok())
        .collect()
}

pub fn source_for(
    agent: &str,
    name: &str,
    all: &Map<String, Value>,
    stacked: &[(String, Server, String)],
) -> Option<(String, Server)> {
    let saved = |a: &str| {
        all.get(a)
            .and_then(|m| m.get(name))
            .and_then(Value::as_object)
            .cloned()
            .map(|s| (a.to_string(), s))
    };
    saved(agent)
        .or_else(|| {
            stacked
                .iter()
                .find(|(n, _, _)| n == name)
                .map(|(_, s, _)| ("stack".to_string(), s.clone()))
        })
        .or_else(|| {
            AGENTS
                .iter()
                .chain(&READ_ONLY)
                .filter(|a| **a != agent)
                .find_map(|a| saved(a))
        })
}

pub fn can_add(agent: &str, name: &str, server: &Server) -> Result<(), String> {
    match agent {
        "claude" => to_claude(server).map(|_| ()),
        _ => to_codex(name, server).map(|_| ()),
    }?;
    if lost_secrets(server) {
        return Err(match server.get("keptWhy").and_then(Value::as_str) {
            Some(why) => format!("the page kept no copy of its secrets: {why}"),
            None => "the page kept no copy of its secrets".into(),
        });
    }
    Ok(())
}

pub fn add_switches(
    servers: &mut Vec<(String, Map<String, Value>)>,
    present: &[&str],
) -> Result<(), String> {
    let Some(home) = home() else { return Ok(()) };
    let lock = TOGGLE.lock().unwrap_or_else(|p| p.into_inner());
    set_keychain_save_failed(false);
    let mut all = catalog()?;
    let stacked = stack_servers();
    let plugin_servers = |agent: &str| -> HashSet<String> {
        let tools = crate::toolplugins::enabled_tools(agent);
        stacked
            .iter()
            .filter(|(_, _, from)| {
                from.strip_prefix("tools/")
                    .is_some_and(|t| tools.contains(t))
            })
            .map(|(name, _, _)| name.clone())
            .collect()
    };
    let codex_plugins = plugin_servers("codex");
    let claude_tools = crate::toolplugins::added_tools("claude");
    let mut owned: Vec<(&str, Map<String, Value>)> = Vec::new();
    for agent in AGENTS.iter().filter(|a| present.contains(a)) {
        let mut mine = own(agent, &home);
        if *agent == "codex" {
            let tables = codex_tables(&home);
            mine.retain(|name, server| {
                !codex_plugins.contains(name) || codex_owns(tables.get(name), server)
            });
        }
        let saved = all.entry(agent.to_string()).or_insert_with(|| json!({}));
        if let Some(saved) = saved.as_object_mut() {
            for (name, server) in &mine {
                let Some(server) = server.as_object() else {
                    continue;
                };
                let copy = redact(agent, name, server.clone(), saved.get(name));
                saved.insert(name.clone(), Value::Object(copy));
            }
        }
        owned.push((agent, mine));
    }
    for agent in READ_ONLY {
        let before = all.get(agent).cloned().unwrap_or(Value::Null);
        let copies: Map<String, Value> = own(agent, &home)
            .into_iter()
            .filter_map(|(name, server)| {
                let server = server.as_object()?.clone();
                let copy = redact(agent, &name, server, before.get(&name));
                Some((name, Value::Object(copy)))
            })
            .collect();
        all.insert(agent.to_string(), Value::Object(copies));
    }
    let moved = moved_file().ok().filter(|f| !f.exists());
    let all_moved = moved.is_some() && move_stored_secrets(&mut all);
    let saved = save_catalog(&all);
    if let Some(file) = moved.filter(|_| saved && all_moved) {
        let _ = fs::write(file, "");
    }
    drop(lock);
    let mut names: Vec<String> = servers.iter().map(|(n, _)| n.clone()).collect();
    for agent in AGENTS.iter().chain(&READ_ONLY) {
        names.extend(
            all.get(*agent)
                .and_then(Value::as_object)
                .into_iter()
                .flat_map(|m| m.keys().cloned()),
        );
    }
    names.extend(stacked.iter().map(|(n, _, _)| n.clone()));
    let mut switches = HashSet::new();
    for name in names {
        if !servers.iter().any(|(n, _)| *n == name) {
            servers.push((name.clone(), Map::new()));
        }
        let row = &mut servers
            .iter_mut()
            .find(|(n, _)| *n == name)
            .expect("the row was added")
            .1;
        let in_stack = stacked.iter().find(|(n, _, _)| *n == name);
        if let Some((_, _, from)) = in_stack {
            row.insert("stack".into(), json!(from));
        }
        let claude_plugin = name
            .strip_prefix("plugin:")
            .and_then(|rest| rest.split_once(':'))
            .map(|(tool, _)| tool)
            .filter(|tool| claude_tools.contains(*tool));
        if let Some(tool) = claude_plugin {
            row.insert("stack".into(), json!(format!("tools/{tool}")));
        }
        for (agent, mine) in &owned {
            let plugin = match *agent {
                "claude" => claude_plugin.is_some(),
                _ => codex_plugins.contains(&name) && !mine.contains_key(&name),
            };
            if plugin {
                if let Some(cell) = row.get_mut(*agent).and_then(Value::as_object_mut) {
                    cell.insert("plugin".into(), json!(true));
                }
                continue;
            }
            let cell = row
                .entry(agent.to_string())
                .or_insert_with(|| json!({ "state": "off", "remote": false }));
            if let Some(server) = mine.get(&name).and_then(Value::as_object) {
                let on = server.get("enabled") != Some(&json!(false));
                cell["switch"] = json!(true);
                cell["on"] = json!(on);
                let blocked = if on {
                    let copy = all.get(*agent).and_then(|m| m.get(&name)).filter(|_| saved);
                    off_blocker(agent, &name, server, copy)
                } else if *agent == "codex" {
                    None
                } else {
                    can_add(agent, &name, server).err()
                };
                match blocked {
                    Some(why) => {
                        cell["switch"] = json!(false);
                        cell["why"] = json!(why);
                    }
                    None => {
                        switches.insert((agent.to_string(), name.clone()));
                    }
                }
                continue;
            }
            if cell["state"] != "off" {
                continue;
            }
            cell["on"] = json!(false);
            let own_copy = all.get(*agent).and_then(|m| m.get(&name)).is_some();
            if in_stack.is_some() && !own_copy {
                cell["copy"] = json!(false);
                continue;
            }
            let source = source_for(agent, &name, &all, &stacked);
            if let Some((from, server)) = &source
                && from != agent
                && app_managed(server)
            {
                cell["why"] = json!(
                    "an app on this computer runs it and adds it to each agent, so turn it on in that app"
                );
                cell["copy"] = json!(false);
                continue;
            }
            match source.map(|(_, s)| can_add(agent, &name, &s)) {
                Some(Ok(())) => {
                    cell["switch"] = json!(true);
                    switches.insert((agent.to_string(), name.clone()));
                }
                Some(Err(why)) => cell["why"] = json!(why),
                None => {
                    cell["why"] = json!("the page has no copy of it");
                    cell["copy"] = json!(false);
                }
            }
        }
    }
    match_connectors(servers, &stacked, &owned, &mut switches);
    servers.sort_by(|a, b| a.0.cmp(&b.0));
    *SWITCHES.lock().unwrap_or_else(|p| p.into_inner()) = Some(switches);
    Ok(())
}
