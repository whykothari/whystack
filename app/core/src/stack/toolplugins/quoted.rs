use super::*;

pub fn quoted(key: &str) -> Result<String, String> {
    if key.contains(['"', '\\', '\n']) {
        return Err(format!("the page cannot write the key {key}"));
    }
    Ok(format!("\"{key}\""))
}

pub fn set_line(text: &str, header: &str, key: &str, value: Option<&str>) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let head = format!("[{header}]");
    let want = header_of(&head);
    let Some(start) = lines.iter().position(|l| header_of(l) == want) else {
        let Some(value) = value else {
            return text.to_string();
        };
        let mut out = text.trim_end().to_string();
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        out.push_str(&format!("{head}\n{key} = {value}\n"));
        return out;
    };
    let end = lines[start + 1..]
        .iter()
        .position(|l| l.trim_start().starts_with('['))
        .map_or(lines.len(), |i| start + 1 + i);
    let is_key = |l: &str| {
        l.trim_start()
            .strip_prefix(key)
            .is_some_and(|rest| rest.trim_start().starts_with('='))
    };
    let at = (start + 1..end).find(|&i| is_key(&lines[i]));
    match (at, value) {
        (Some(i), Some(v)) => lines[i] = format!("{key} = {v}"),
        (None, Some(v)) => lines.insert(start + 1, format!("{key} = {v}")),
        (Some(i), None) => {
            lines.remove(i);
            let end = end - 1;
            let empty = lines[start + 1..end].iter().all(|l| {
                let t = l.trim();
                t.is_empty() || t.starts_with('#')
            });
            if empty {
                lines.drain(start..end);
                let blank = |l: Option<&String>| l.is_none_or(|l| l.trim().is_empty());
                if start > 0 && blank(lines.get(start - 1)) && blank(lines.get(start)) {
                    lines.remove(start - 1);
                }
            }
        }
        (None, None) => {}
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

pub static CONFIG: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub fn config_lock() -> std::sync::MutexGuard<'static, ()> {
    CONFIG.lock().unwrap_or_else(|p| p.into_inner())
}

pub fn edit_toml(
    project: Option<&Path>,
    path: &Path,
    table: &str,
    name: &str,
    key: &str,
    value: Option<Value>,
) -> Result<(), String> {
    let _lock = config_lock();
    edit_toml_locked(project, path, table, name, key, value)
}

pub fn edit_toml_locked(
    project: Option<&Path>,
    path: &Path,
    table: &str,
    name: &str,
    key: &str,
    value: Option<Value>,
) -> Result<(), String> {
    let Some(new) = toml_edit(path, table, name, key, value)? else {
        return Ok(());
    };
    let note = format!("set {key} of {name} in {}", short(path));
    let edit = match project {
        Some(dir) => Edit::project(dir, &note),
        None => Edit::computer(&note),
    };
    crate::engine::edit::save(edit.write(path, &new, 0o600))
}

pub fn toml_edit(
    path: &Path,
    table: &str,
    name: &str,
    key: &str,
    value: Option<Value>,
) -> Result<Option<String>, String> {
    let old = read_config(path)?;
    let bare = format!("{table}.{name}");
    let is_bare = name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    let keys: Vec<String> = table.split('.').chain([name]).map(str::to_string).collect();
    let header = if is_bare && old.lines().any(|l| header_of(l).as_ref() == Some(&keys)) {
        bare
    } else {
        format!("{table}.{}", quoted(name)?)
    };
    let literal = value.as_ref().map(Value::to_string);
    let new = set_line(&old, &header, key, literal.as_deref());
    let parsed: Value =
        toml::from_str(&new).map_err(|e| format!("the edit would break {}: {e}", short(path)))?;
    let got = &parsed[table][name][key];
    let want = value.unwrap_or(Value::Null);
    if *got != want {
        return Err(format!("the page could not set {key} in {}", short(path)));
    }
    Ok((new != old).then_some(new))
}

pub fn clear_claude_project(dir: &Path, id: &str) -> Result<(), String> {
    let path = dir.join(".claude/settings.local.json");
    let Ok(text) = fs::read_to_string(&path) else {
        return Ok(());
    };
    let mut value: Value = serde_json::from_str(&text)
        .map_err(|e| format!("{} is not valid JSON: {e}", short(&path)))?;
    let Some(plugins) = value["enabledPlugins"].as_object_mut() else {
        return Ok(());
    };
    if plugins.shift_remove(id).is_none() {
        return Ok(());
    }
    if plugins.is_empty()
        && let Some(object) = value.as_object_mut()
    {
        object.shift_remove("enabledPlugins");
    }
    let text = serde_json::to_string_pretty(&value).map_err(|e| e.to_string())? + "\n";
    let note = format!("cleared the project setting of {id}");
    crate::engine::edit::save(Edit::project(dir, &note).write(&path, &text, 0o600))
}

pub fn trust_codex_project(home: &Path, dir: &Path) -> Result<(), String> {
    if codex_trusted(home, dir) {
        return Ok(());
    }
    let path = dir.to_string_lossy();
    edit_toml(
        None,
        &codex_config(home),
        "projects",
        &path,
        "trust_level",
        Some(json!("trusted")),
    )
}

pub fn set_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let agent = value["agent"].as_str().ok_or("agent is missing")?;
    let what = value["what"].as_str().ok_or("what is missing")?;
    if !AGENTS.contains(&agent) {
        return Err(format!("the page cannot change plugins in {agent}"));
    }
    if what == "trust" {
        if agent != "codex" {
            return Err("only Codex has project trust on this page".into());
        }
        let dir =
            resolve(value["dir"].as_str().unwrap_or_default())?.ok_or("pick a project to trust")?;
        let home = home().ok_or("cannot find your home folder")?;
        trust_codex_project(&home, &dir)?;
        return Ok(json!({ "ok": true }).to_string());
    }
    let tool = value["tool"].as_str().ok_or("tool is missing")?;
    let on = value["on"].as_bool();
    let m = market()?;
    if !m.tools.iter().any(|t| t == tool) {
        return Err(format!("{tool} is not a tool plugin in the marketplace"));
    }
    let home = home().ok_or("cannot find your home folder")?;
    let repo = root()?;
    let id = format!("{tool}@{}", m.name);
    let state = |h: &Path| {
        if agent == "claude" {
            read_claude(h, &m, &repo)
        } else {
            read_codex(h, &m, &repo)
        }
    };
    let config = codex_config(&home);
    match what {
        "mac" => {
            let on = on.ok_or("on is missing")?;
            if on {
                ensure_market(agent, &home, &m, &repo)?;
                if agent == "claude" {
                    run(agent, &home, &["plugin", "install", &id, "--scope", "user"])?;
                    run(agent, &home, &["plugin", "disable", &id, "--scope", "user"])?;
                } else {
                    run(agent, &home, &["plugin", "add", &id])?;
                    edit_toml(None, &config, "plugins", &id, "enabled", Some(json!(false)))?;
                }
            } else if agent == "claude" {
                run(
                    agent,
                    &home,
                    &["plugin", "uninstall", &id, "--scope", "user"],
                )?;
            } else {
                run(agent, &home, &["plugin", "remove", &id])?;
            }
        }
        "every" => {
            let on = on.ok_or("on is missing")?;
            if !state(&home).added.contains(&id) {
                return Err(format!("add {tool} to this computer in {agent} first"));
            }
            if agent == "claude" {
                let verb = if on { "enable" } else { "disable" };
                run(agent, &home, &["plugin", verb, &id, "--scope", "user"])?;
            } else {
                edit_toml(None, &config, "plugins", &id, "enabled", Some(json!(on)))?;
            }
        }
        "project" => {
            let dir = resolve(value["dir"].as_str().unwrap_or_default())?
                .ok_or("pick a project for a project setting")?;
            let file = if agent == "claude" {
                dir.join(".claude/settings.local.json")
            } else {
                dir.join(".codex/config.toml")
            };
            crate::workspace::no_links_between(&dir, &file)?;
            if fs::symlink_metadata(&file).is_ok_and(|m| m.file_type().is_symlink()) {
                return Err(format!(
                    "{} is a link, so the page does not write through it",
                    short(&file)
                ));
            }
            if on == Some(true) && !state(&home).added.contains(&id) {
                return Err(format!("add {tool} to this computer in {agent} first"));
            }
            if agent == "claude" {
                match on {
                    Some(on) => {
                        let verb = if on { "enable" } else { "disable" };
                        run(agent, &dir, &["plugin", verb, &id, "--scope", "local"])?;
                    }
                    None => clear_claude_project(&dir, &id)?,
                }
            } else {
                if on.is_some() && !codex_trusted(&home, &dir) {
                    return Err(
                        "trust this project in Codex first, with the Trust button on this page"
                            .into(),
                    );
                }
                edit_toml(
                    Some(&dir),
                    &dir.join(".codex/config.toml"),
                    "plugins",
                    &id,
                    "enabled",
                    on.map(|b| json!(b)),
                )?;
            }
        }
        _ => return Err(format!("unknown setting {what}")),
    }
    Ok(json!({ "ok": true }).to_string())
}
