use super::*;

pub fn jobs_json(dir: &str) -> Result<String, String> {
    Ok(json!({ "jobs": jobs_for(&resolve(dir)?) }).to_string())
}

pub fn checked(body: &str) -> Result<(PathBuf, String, String, PathBuf), String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let dir = dir_from(&value)?;
    let agent = value["agent"].as_str().ok_or("agent is missing")?.to_string();
    let name = value["name"].as_str().ok_or("name is missing")?.to_string();
    let bin = agent_bin(&agent)?;
    let known = KNOWN
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .as_ref()
        .and_then(|k| k.get(&key(&agent, &dir)).cloned())
        .unwrap_or_default();
    if name.starts_with('-') || !known.contains(&name) {
        return Err(format!("{agent} lists no remote server named {name} here; check again first"));
    }
    Ok((dir, agent, name, bin))
}

fn sign_in_args(agent: &str, act: &str, dir: &Path, name: &str) -> Result<Vec<String>, String> {
    let home = home().ok_or("cannot find your home folder")?;
    Ok(adapters::sign_in_args(agent, act, &home, dir, name))
}

pub fn login_json(body: &str) -> Result<String, String> {
    let (dir, agent, name, bin) = checked(body)?;
    if acts(&agent).mcp_login_needs_terminal() {
        let (dir, bin) = (dir.to_string_lossy(), bin.to_string_lossy());
        run_program::run(terminal::launch(&dir, &bin, &["mcp", "login", &name])?.with_stderr())
            .map_err(|e| e.to_string())
            .and_then(|out| if out.ok { Ok(()) } else { Err(out.stderr.trim().to_string()) })
            .map_err(|e| format!("cannot open a terminal for {agent} mcp login: {e}"))?;
        return Ok(json!({ "ok": true, "terminal": true }).to_string());
    }
    let mut jobs = JOBS.lock().unwrap_or_else(|p| p.into_inner());
    if jobs.iter().any(|j| j.state == "waiting" && j.dir == dir && j.agent == agent && j.name == name) {
        return Err(format!("a sign-in to {name} in {agent} already waits for the browser"));
    }
    let child = run_program::spawn(
        Spec::new(bin).current_dir(&dir).args(sign_in_args(&agent, "login", &dir, &name)?),
        Stdio::null(),
        Stdio::null(),
    )
    .map_err(|e| format!("cannot start {agent} mcp login: {e}"))?;
    jobs.retain(|j| !(j.dir == dir && j.agent == agent && j.name == name));
    jobs.push(Job { dir, agent, name, child, started: Instant::now(), state: "waiting" });
    Ok(json!({ "ok": true }).to_string())
}

pub fn logout_json(body: &str) -> Result<String, String> {
    let (dir, agent, name, bin) = checked(body)?;
    let mut command = Spec::new(bin);
    command.current_dir(&dir).args(sign_in_args(&agent, "logout", &dir, &name)?);
    let (ok, _) = run_capped(&mut command, LOGOUT_LIMIT)?;
    Ok(json!({ "ok": ok }).to_string())
}
