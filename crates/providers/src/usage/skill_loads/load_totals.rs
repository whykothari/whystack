use super::*;

pub fn count_all(files: &[LogFile], first_day: u64) -> Vec<Counts> {
    let mut lock = SEEN.lock().unwrap_or_else(|p| p.into_inner());
    let seen = lock.get_or_insert_with(load_seen);
    let todo: Vec<(usize, u64, Counts)> = files
        .iter()
        .enumerate()
        .filter_map(|(i, file)| plan(seen, file).map(|(from, before)| (i, from, before)))
        .collect();
    let workers = thread::available_parallelism().map_or(4, |n| n.get());
    let chunk = todo.len().div_ceil(workers).max(1);
    let counted: Vec<(usize, Entry)> = thread::scope(|scope| {
        let handles: Vec<_> = todo
            .chunks(chunk)
            .map(|part| {
                scope.spawn(move || {
                    part.iter()
                        .filter_map(|(i, from, before)| {
                            let (path, source, size, time) = &files[*i];
                            let (offset, text) = read_lines(path, *from)?;
                            let mut counts = before.clone();
                            counts.add(&count_text(
                                &text,
                                SOURCES[*source].kind,
                                *time / DAY_NANOS,
                            ));
                            Some((
                                *i,
                                Entry {
                                    size: *size,
                                    time: *time,
                                    offset,
                                    counts,
                                },
                            ))
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap_or_default())
            .collect()
    });
    let changed = !counted.is_empty() || seen.len() != files.len();
    for (i, mut entry) in counted {
        entry.counts.days.retain(|day, _| *day >= first_day);
        seen.insert(files[i].0.clone(), entry);
    }
    seen.retain(|path, _| files.iter().any(|f| &f.0 == path));
    if changed {
        let _ = store_seen(seen);
    }
    files
        .iter()
        .map(|f| seen.get(&f.0).map(|e| e.counts.clone()).unwrap_or_default())
        .collect()
}

pub type ByProvider = BTreeMap<&'static str, u64>;

pub fn by_json(by: &ByProvider) -> Value {
    let map: Map<String, Value> = by
        .iter()
        .map(|(id, n)| (id.to_string(), json!(n)))
        .collect();
    Value::Object(map)
}

pub fn sum(by: &ByProvider) -> u64 {
    by.values().sum()
}

pub fn skill_names(owner: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(owner.join("skills"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|f| f.path().join("SKILL.md").is_file())
        .map(|f| f.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

pub fn owners(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut list: Vec<(String, PathBuf)> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
        .collect();
    list.sort();
    list
}

pub fn tool_servers(tool: &Path) -> Vec<String> {
    let text = fs::read_to_string(tool.join("mcp.json")).unwrap_or_default();
    let parsed: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    let mut names: Vec<String> = parsed["mcpServers"]
        .as_object()
        .map(|servers| servers.keys().cloned().collect())
        .unwrap_or_default();
    names.sort();
    names
}

pub fn sort_rows(rows: &mut [Value], key: &str) {
    rows.sort_by(|a, b| {
        b["total"]
            .as_u64()
            .cmp(&a["total"].as_u64())
            .then(a[key].as_str().cmp(&b[key].as_str()))
    });
}

pub fn result_file() -> Result<PathBuf, String> {
    Ok(state_dir()?.join("usage.json"))
}

pub fn usage_json(fresh: bool) -> Result<String, String> {
    let file = result_file()?;
    if !fresh
        && let Some(mut saved) = fs::read_to_string(&file)
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
    {
        saved["cached"] = json!(true);
        return Ok(saved.to_string());
    }
    let mut result = count_usage()?;
    result["readAt"] = json!(seconds_now());
    if let Err(e) = save(&file, &result.to_string()) {
        result["saveError"] = json!(e);
    }
    result["cached"] = json!(false);
    Ok(result.to_string())
}

pub fn count_usage() -> Result<Value, String> {
    let root = stack()?;
    let home = home().ok_or("cannot find your home folder")?;
    if !root.join("roles").is_dir() {
        return Err("cannot read roles".to_string());
    }

    let since = SystemTime::now() - Duration::from_secs(DAYS * 24 * 60 * 60);
    let mut files = Vec::new();
    for (i, source) in SOURCES.iter().enumerate() {
        if !crate::agents::connected_agents::usable(source.id) {
            continue;
        }
        logs(&home.join(source.dir), since, i, &mut files);
    }
    let mut skill_loads: HashMap<String, ByProvider> = HashMap::new();
    let mut mcp_calls: HashMap<String, ByProvider> = HashMap::new();
    let first_day = nanos(since) / DAY_NANOS;
    for (counts, file) in count_all(&files, first_day).iter().zip(&files) {
        let id = SOURCES[file.1].id;
        let counts = counts.since(first_day);
        for (name, n) in &counts.skills {
            *skill_loads
                .entry(name.clone())
                .or_default()
                .entry(id)
                .or_default() += n;
        }
        for (server, n) in &counts.mcp {
            *mcp_calls
                .entry(server.clone())
                .or_default()
                .entry(id)
                .or_default() += n;
        }
    }

    let roles = owners(&root.join("roles"));
    let tools = owners(&root.join("tools"));
    let mut skills = Vec::new();
    let mut stack_loads: ByProvider = BTreeMap::new();
    for (kind, list) in [("role", &roles), ("tool", &tools)] {
        for (owner, dir) in list {
            for name in skill_names(dir) {
                let by = skill_loads.get(&name).cloned().unwrap_or_default();
                for (id, n) in &by {
                    *stack_loads.entry(id).or_default() += n;
                }
                skills.push(json!({ "name": name, "owner": owner, "kind": kind, "by": by_json(&by), "total": sum(&by) }));
            }
        }
    }
    sort_rows(&mut skills, "name");

    let mut server_tool: HashMap<String, String> = HashMap::new();
    let mut tool_rows = Vec::new();
    for (name, dir) in &tools {
        let names = skill_names(dir);
        let servers = tool_servers(dir);
        let mut by: ByProvider = BTreeMap::new();
        for counts in names
            .iter()
            .filter_map(|n| skill_loads.get(n))
            .chain(servers.iter().filter_map(|s| mcp_calls.get(s)))
        {
            for (id, n) in counts {
                *by.entry(id).or_default() += n;
            }
        }
        for server in &servers {
            server_tool.insert(server.clone(), name.clone());
        }
        tool_rows.push(json!({ "name": name, "skills": names, "servers": servers, "by": by_json(&by), "total": sum(&by) }));
    }
    sort_rows(&mut tool_rows, "name");

    let mut servers: Vec<Value> = mcp_calls
        .iter()
        .map(|(server, by)| json!({ "server": server, "tool": server_tool.get(server), "by": by_json(by), "total": sum(by) }))
        .collect();
    sort_rows(&mut servers, "server");

    let providers: Vec<Value> = AGENTS
        .iter()
        .map(|p| {
            let read = has_logs(p.id) && crate::agents::connected_agents::usable(p.id);
            let sessions = SOURCES
                .iter()
                .position(|s| s.id == p.id)
                .map(|i| files.iter().filter(|f| f.1 == i).count());
            let calls: u64 = mcp_calls.values().filter_map(|by| by.get(p.id)).sum();
            json!({
                "id": p.id,
                "name": p.name,
                "logs": read,
                "sessions": sessions,
                "skill_loads": stack_loads.get(p.id).copied().unwrap_or(0),
                "mcp_calls": calls,
            })
        })
        .collect();

    Ok(json!({
        "days": DAYS,
        "providers": providers,
        "skills": skills,
        "tools": tool_rows,
        "mcp": servers,
    }))
}
