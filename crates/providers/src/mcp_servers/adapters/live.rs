use super::*;

const SIGN_IN_LABEL: &str = "needs sign-in";
const OFF_LABEL: &str = "disabled in config";

fn parse_pi(text: &str) -> Option<Rows> {
    let list: Value = serde_json::from_str(text).ok()?;
    let read = |entry: &Value| {
        let state = match entry["state"].as_str() {
            _ if entry["enabled"] == false => "disabled",
            Some("connected") => "ok",
            Some("needs-auth") => "needs_login",
            Some("failed") => "failed",
            _ => "listed",
        };
        let remote = entry["transport"].as_str().is_some_and(|s| s.starts_with("http"));
        let mut info = row(state, remote);
        if entry["authProvider"].is_string() {
            info["providerLogin"] = json!(true);
        }
        Some((entry["name"].as_str()?.to_string(), info))
    };
    Some(list["servers"].as_array()?.iter().filter_map(read).collect())
}

fn parse_doctor(text: &str) -> Option<Rows> {
    let report: Value = serde_json::from_str(text).ok()?;
    let read = |entry: &Value| {
        let failed =
            |label: &str| entry["checks"].as_array().is_some_and(|all| all.iter().any(|c| c["label"] == label));
        let state = if entry["healthy"] == true {
            "ok"
        } else if failed(OFF_LABEL) {
            "disabled"
        } else if failed(SIGN_IN_LABEL) {
            "needs_login"
        } else {
            "failed"
        };
        let mut info = row(state, entry["transport"] != "stdio");
        if entry["source"] != "config" {
            info["inherited"] = json!(true);
        }
        Some((entry["name"].as_str()?.to_string(), info))
    };
    Some(report["servers"].as_array()?.iter().filter_map(read).collect())
}

fn live(agent: &str, dir: &Path) -> Option<Rows> {
    let (bin, args): (_, &[&str]) = match agent {
        "antigravity" => ("agy", &["mcp", "list"]),
        "opencode" => (agent, &["mcp", "list"]),
        "pi" => (agent, &["mcp", "list", "--json"]),
        "grok" => (agent, &["mcp", "doctor", "--json"]),
        _ => return None,
    };
    let mut command = Spec::new(find_bin(bin)?);
    command.current_dir(dir).args(args);
    let (_, text) = run_capped(&mut command, LIST_LIMIT).ok()?;
    match agent {
        "opencode" => Some(parse_opencode(&text)),
        "antigravity" => Some(parse_antigravity(&text)),
        "pi" => parse_pi(&text),
        _ => parse_doctor(&text),
    }
}

const OFF_AT_HOME: &str = "It is off on this computer. Turn it on there first.";

fn project_entries(agent: &str, home: &Path, dir: &Path, servers: &mut Map<String, Value>) -> Result<(), String> {
    if home_off_wins(agent) {
        for entry in servers.values_mut().filter(|e| e["enabled"] == false) {
            entry["why"] = json!(OFF_AT_HOME);
        }
    }
    for (name, entry) in settings(agent, dir, true)? {
        match servers.get_mut(&name) {
            Some(base) if agent == "pi" && entry.get("type").is_none() => base["enabled"] = entry["enabled"].clone(),
            Some(base) if base["why"].is_string() && entry["command"] == OFF_COMMAND => {}
            _ => {
                servers.insert(name, entry);
            }
        }
    }
    if agent != "copilot" {
        return Ok(());
    }
    for (path, local) in
        [(home.join(COPILOT_HOME), false), (dir.join(COPILOT_SHARED), false), (dir.join(COPILOT_LOCAL), true)]
    {
        for name in off_list(&document(&path)?.1, COPILOT_OFF)? {
            let Some(entry) = servers.get_mut(&name) else { continue };
            entry["enabled"] = json!(false);
            if !local {
                entry["why"] = json!("Copilot settings outside this project's local file turn it off.");
            }
        }
    }
    Ok(())
}

fn merged(agent: &str, servers: Map<String, Value>, mut checks: Rows) -> Rows {
    let mut rows = Vec::new();
    for (name, entry) in servers {
        let status = checks.iter().position(|(n, _)| *n == name).map(|i| checks.remove(i).1);
        let remote = entry["url"].is_string();
        let mut info = status.unwrap_or_else(|| row("listed", remote));
        info["remote"] = json!(remote);
        if entry["enabled"] == false {
            info["state"] = json!("disabled");
        } else if info["state"] == "disabled" {
            info["state"] = json!("listed");
        }
        if let Some(why) = entry.get("why") {
            info["why"] = why.clone();
        }
        rows.push((name, info));
    }
    for (name, mut info) in checks {
        if info["inherited"] != true {
            info["why"] = json!(format!("It comes from outside the {agent} MCP file."));
        }
        rows.push((name, info));
    }
    rows
}

fn off_names(agent: &str, home: &Path) -> Result<Vec<String>, String> {
    if agent != "grok" {
        return Ok(Vec::new());
    }
    off_list(&document(&config_path(agent, home, false)?)?.1, GROK_OFF)
}

fn project_blocker(agent: &str, home: &Path, dir: &Path) -> Option<String> {
    if removes_entry(agent) {
        return Some(NO_PROJECT_SWITCH.into());
    }
    trust_blocker(agent, home, dir).or_else(|| write_blocker(agent, dir, true).err())
}

pub fn checked_rows(agent: &str, home: &Path, dir: &Path) -> Result<Rows, String> {
    let project = dir != home;
    let mut servers = settings(agent, home, false)?;
    if project {
        project_entries(agent, home, dir, &mut servers)?;
    }
    let mut rows = merged(agent, servers, live(agent, dir).unwrap_or_default());
    for (_, info) in &mut rows {
        if let Some(info) = info.as_object_mut() {
            info.shift_remove("detail");
        }
    }
    if project {
        let blocker = project_blocker(agent, home, dir);
        let off = off_names(agent, home)?;
        for (name, info) in &mut rows {
            if off.contains(name) {
                info["state"] = json!("disabled");
                info["why"] = json!(OFF_AT_HOME);
            }
            if let Some(why) = &blocker {
                info["why"] = json!(why);
            }
            info["switch"] = json!(info["why"].is_null());
            info["on"] = json!(info["state"] != "disabled");
        }
    }
    Ok(rows)
}

#[cfg(test)]
mod tests;
