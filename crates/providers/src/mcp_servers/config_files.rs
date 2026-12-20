use super::*;

pub fn parse_opencode(text: &str) -> Rows {
    const MARKS: &[char] = &['✓', '✗', '⚠', '●', '○', '◇', '◆', '│', '┌', '└', '■', '*'];
    plain(text)
        .lines()
        .filter_map(|line| {
            let line = line.trim_start_matches(|c: char| c.is_whitespace() || MARKS.contains(&c));
            let (name, status) = line.split_once(char::is_whitespace)?;
            let status = status.trim().to_lowercase();
            let state = if status.starts_with("needs auth") {
                "needs_login"
            } else if status.starts_with("connected") {
                "ok"
            } else if status.starts_with("disabled") {
                "disabled"
            } else if status.starts_with("failed") || status.starts_with("needs client") {
                "failed"
            } else {
                return None;
            };
            let detail = (state == "failed").then(|| status.clone());
            Some((name.to_string(), row_with(state, false, None, detail)))
        })
        .collect()
}

pub fn parse_antigravity(text: &str) -> Rows {
    plain(text)
        .lines()
        .filter_map(|line| {
            let mut cells = line.split_whitespace();
            let (name, kind, status) = (cells.next()?, cells.next()?, cells.next()?);
            if name == "NAME" {
                return None;
            }
            let state = match status {
                "enabled" => "listed",
                "disabled" => "disabled",
                _ => return None,
            };
            Some((name.to_string(), row(state, kind != "stdio")))
        })
        .collect()
}

pub fn strict_json(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let (mut i, mut in_string) = (0, false);
    while i < chars.len() {
        let c = chars[i];
        if in_string {
            out.push(c);
            if c == '\\' && i + 1 < chars.len() {
                out.push(chars[i + 1]);
                i += 1;
            } else if c == '"' {
                in_string = false;
            }
        } else if c == '"' {
            in_string = true;
            out.push(c);
        } else if c == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        } else if c == '/' && chars.get(i + 1) == Some(&'*') {
            i += 2;
            while i < chars.len() && !(chars[i] == '*' && chars.get(i + 1) == Some(&'/')) {
                i += 1;
            }
            i += 2;
            continue;
        } else if c == '}' || c == ']' {
            let end = out.trim_end().len();
            if out[..end].ends_with(',') {
                out.truncate(end - 1);
            }
            out.push(c);
        } else {
            out.push(c);
        }
        i += 1;
    }
    out
}

pub fn config_file(path: &Path, key: &str) -> Result<Option<Rows>, String> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Ok(None);
    };
    let value: Value =
        serde_json::from_str(&strict_json(&text)).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let Some(servers) = value[key].as_object() else {
        return Ok(Some(Vec::new()));
    };
    Ok(Some(
        servers
            .iter()
            .map(|(name, server)| {
                let off = server["disabled"] == true || server["enabled"] == false;
                let kind = server["type"].as_str().unwrap_or("");
                let remote = server["url"].is_string() || matches!(kind, "http" | "sse" | "streamable-http");
                (name.clone(), row(if off { "disabled" } else { "listed" }, remote))
            })
            .collect(),
    ))
}

pub fn config_rows(files: &[PathBuf], key: &str) -> Result<Option<Rows>, String> {
    let mut found = None;
    for path in files {
        if let Some(rows) = config_file(path, key)? {
            let all: &mut Rows = found.get_or_insert_with(Vec::new);
            for (name, value) in rows {
                if !all.iter().any(|(n, _)| *n == name) {
                    all.push((name, value));
                }
            }
        }
    }
    Ok(found)
}

pub fn config_files(agent: &str, dir: &Path, home: &Path) -> (Vec<PathBuf>, &'static str) {
    let project = |rel: &str| (dir != home).then(|| dir.join(rel));
    let user_code = if cfg!(target_os = "macos") {
        home.join("Library/Application Support/Code/User/mcp.json")
    } else {
        home.join(".config/Code/User/mcp.json")
    };
    match agent {
        "cursor" => {
            (project(".cursor/mcp.json").into_iter().chain([home.join(".cursor/mcp.json")]).collect(), "mcpServers")
        }
        "vscode" => (project(".vscode/mcp.json").into_iter().chain([user_code]).collect(), "servers"),
        "copilot" => (vec![home.join(".copilot/mcp-config.json")], "mcpServers"),
        _ => (Vec::new(), ""),
    }
}

pub fn run_in(agent: &str, bin: &Path, dir: &Path, args: &[&str]) -> Result<String, String> {
    let mut command = Spec::new(bin);
    command.current_dir(dir).args(args);
    let (ok, text) = run_capped(&mut command, LIST_LIMIT)?;
    if !ok {
        return Err(format!("{agent} {} failed", args.join(" ")));
    }
    Ok(text)
}

pub fn list(agent: &str, dir: &Path) -> Result<Option<Rows>, String> {
    let bin = |name: &str| find_bin(name);
    let rows = match agent {
        "claude" => {
            let Some(bin) = bin("claude") else {
                return Ok(None);
            };
            let mut rows = parse_claude(&run_in(agent, &bin, dir, &["mcp", "list"])?);
            if let Some(home) = home().filter(|h| h != dir)
                && let Some(cfg) = load(&crate::agents::adapters::claude::claude_json(&home))
            {
                let off = &cfg["projects"][dir.display().to_string()]["disabledMcpServers"];
                for name in off.as_array().into_iter().flatten().filter_map(Value::as_str) {
                    if let Some((_, info)) = rows.iter_mut().find(|(n, _)| n == name) {
                        info["state"] = json!("disabled");
                    } else {
                        rows.push((name.into(), row("disabled", false)));
                    }
                }
            }
            rows
        }
        "codex" => {
            let Some(bin) = bin("codex") else {
                return Ok(None);
            };
            let text = run_in(agent, &bin, dir, &["mcp", "list", "--json"])?;
            let config = parse_codex(&text)?;
            if home().as_deref() == Some(dir) {
                crate::mcp_servers::sync::keep_codex(serde_json::from_str(&text).unwrap_or_default());
            }
            let status = codex_status(&bin, dir);
            if let Ok(status) = &status {
                keep_sizes(status, &serde_json::from_str::<Vec<Value>>(&text).unwrap_or_default());
            }
            codex_rows(&config, status.as_deref().map_err(String::as_str))
        }
        "opencode" => {
            let Some(bin) = bin("opencode") else {
                return Ok(None);
            };
            parse_opencode(&run_in(agent, &bin, dir, &["mcp", "list"])?)
        }
        "antigravity" => {
            let Some(bin) = bin("agy") else {
                return Ok(None);
            };
            parse_antigravity(&run_in(agent, &bin, dir, &["mcp", "list"])?)
        }
        _ => {
            let home = home().ok_or("cannot find your home folder")?;
            let (files, key) = config_files(agent, dir, &home);
            match config_rows(&files, key)? {
                Some(rows) => rows,
                None => return Ok(None),
            }
        }
    };
    if AGENTS.iter().any(|p| p.id == agent && p.mcp) {
        let remote: Vec<String> = rows.iter().filter(|(_, r)| r["remote"] == true).map(|(n, _)| n.clone()).collect();
        KNOWN
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get_or_insert_with(HashMap::new)
            .insert(key(agent, dir), remote);
    }
    Ok(Some(rows))
}

pub fn jobs_for(dir: &Path) -> Vec<Value> {
    let mut jobs = JOBS.lock().unwrap_or_else(|p| p.into_inner());
    for job in jobs.iter_mut().filter(|j| j.state == "waiting") {
        match job.child.try_wait() {
            Ok(Some(status)) => job.state = if status.success() { "done" } else { "failed" },
            Ok(None) if job.started.elapsed() > LOGIN_LIMIT => {
                run_program::kill_group(job.child.id());
                let _ = job.child.kill();
                let _ = job.child.wait();
                job.state = "timed_out";
            }
            Ok(None) => {}
            Err(_) => job.state = "failed",
        }
    }
    jobs.iter()
        .filter(|j| j.dir == dir)
        .map(|j| json!({ "agent": j.agent, "name": j.name, "state": j.state }))
        .collect()
}

pub fn resolve(dir: &str) -> Result<PathBuf, String> {
    if dir == "~" {
        home().ok_or_else(|| "cannot find your home folder".to_string())
    } else {
        whystack_projects::workspace::allowed(dir)
    }
}

pub fn dir_from(value: &Value) -> Result<PathBuf, String> {
    resolve(value["dir"].as_str().ok_or("dir is missing")?)
}

pub fn status_json(dir: &str, fresh: bool) -> Result<String, String> {
    let path = resolve(dir)?;
    let file = (dir == "~").then(|| state_dir().map(|d| d.join(SAVED))).transpose()?;
    if !fresh && let Some(mut saved) = file.as_deref().and_then(load) {
        if let Some(agents) = saved["agents"].as_array_mut() {
            agents.retain(|a| a.as_str().is_some_and(crate::agents::connected_agents::usable));
        }
        saved["cached"] = json!(true);
        saved["jobs"] = json!(jobs_for(&path));
        return Ok(saved.to_string());
    }
    let mut result = read_all(&path);
    result["checkedAt"] = json!(seconds_now());
    if let Some(file) = file
        && let Err(e) = save_with(&file, &result.to_string(), Some(0o600))
    {
        result["saveError"] = json!(e);
    }
    result["cached"] = json!(false);
    result["jobs"] = json!(jobs_for(&path));
    Ok(result.to_string())
}

pub const SAVED: &str = "mcp-status.json";

pub fn read_all(dir: &Path) -> Value {
    let dir = dir.to_path_buf();
    let results: Vec<(&str, Result<Option<Rows>, String>)> = thread::scope(|scope| {
        let handles: Vec<_> = READERS
            .iter()
            .filter(|agent| crate::agents::connected_agents::usable(agent))
            .map(|&agent| {
                let dir = &dir;
                (agent, scope.spawn(move || list(agent, dir)))
            })
            .collect();
        handles
            .into_iter()
            .map(|(agent, h)| (agent, h.join().unwrap_or_else(|_| Err("the read stopped".to_string()))))
            .collect()
    });
    let mut agents = Vec::new();
    let mut servers: Vec<(String, serde_json::Map<String, Value>)> = Vec::new();
    let mut errors = serde_json::Map::new();
    let user = home().as_deref() == Some(dir.as_path());
    for (agent, result) in results {
        match result {
            Ok(None) => {}
            Ok(Some(rows)) if rows.is_empty() && !user => {}
            Ok(Some(rows)) => {
                agents.push(agent);
                for (name, value) in rows {
                    match servers.iter_mut().find(|(n, _)| *n == name) {
                        Some((_, entry)) => {
                            entry.insert(agent.to_string(), value);
                        }
                        None => servers.push((name, serde_json::Map::from_iter([(agent.to_string(), value)]))),
                    }
                }
            }
            Err(e) => {
                agents.push(agent);
                errors.insert(agent.to_string(), json!(e));
            }
        }
    }
    if user && let Err(e) = crate::mcp_servers::sync::add_switches(&mut servers, &agents) {
        for agent in crate::mcp_servers::sync::AGENTS.iter().filter(|a| agents.contains(a)) {
            errors.entry(agent.to_string()).or_insert_with(|| json!(e));
        }
    }
    servers.sort_by(|a, b| a.0.cmp(&b.0));
    let servers: Vec<Value> = servers
        .into_iter()
        .map(|(name, mut agents)| {
            for cell in agents.values_mut().filter_map(Value::as_object_mut) {
                cell.shift_remove("endpoint");
            }
            agents.insert("name".to_string(), json!(name));
            Value::Object(agents)
        })
        .collect();
    let checks: serde_json::Map<String, Value> = agents.iter().map(|a| (a.to_string(), json!(check_kind(a)))).collect();
    json!({ "agents": agents, "checks": checks, "servers": servers, "errors": errors, "switches": user })
}
