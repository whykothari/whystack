use super::*;

pub const LOGIN_LIMIT: Duration = Duration::from_secs(300);

pub struct LoginJob {
    pub id: &'static str,
    pub child: Child,
    pub started: Instant,
    pub state: &'static str,
}

pub static LOGINS: Mutex<Vec<LoginJob>> = Mutex::new(Vec::new());

pub fn login_jobs() -> Vec<Value> {
    let mut jobs = LOGINS.lock().unwrap_or_else(|p| p.into_inner());
    for job in jobs.iter_mut().filter(|j| j.state == "waiting") {
        match job.child.try_wait() {
            Ok(Some(status)) => job.state = if status.success() { "done" } else { "failed" },
            Ok(None) if job.started.elapsed() > LOGIN_LIMIT => {
                let _ = job.child.kill();
                let _ = job.child.wait();
                job.state = "timed_out";
            }
            Ok(None) => {}
            Err(_) => job.state = "failed",
        }
    }
    jobs.iter()
        .map(|j| json!({ "id": j.id, "state": j.state }))
        .collect()
}

pub fn login_jobs_json() -> Result<String, String> {
    Ok(json!({ "jobs": login_jobs() }).to_string())
}

pub fn login_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let id = value["id"].as_str().ok_or("id is missing")?;
    let agent = AGENTS
        .iter()
        .find(|p| p.id == id)
        .ok_or_else(|| format!("no provider named {id}"))?;
    if agent.login.is_empty() {
        return Err(format!("the page cannot sign in to {}", agent.name));
    }
    let bin = agent
        .bins
        .iter()
        .find_map(|name| find_bin(name))
        .ok_or_else(|| format!("cannot find the {} CLI on this computer", agent.name))?;
    let mut jobs = LOGINS.lock().unwrap_or_else(|p| p.into_inner());
    if jobs
        .iter()
        .any(|j| j.id == agent.id && j.state == "waiting")
    {
        return Err(format!(
            "a sign-in to {} already waits for the browser",
            agent.name
        ));
    }
    let child = run_program::spawn(Spec::new(bin).args(agent.login), Stdio::null(), Stdio::null())
        .map_err(|e| format!("cannot start the sign-in: {e}"))?;
    jobs.retain(|j| j.id != agent.id);
    jobs.push(LoginJob {
        id: agent.id,
        child,
        started: Instant::now(),
        state: "waiting",
    });
    Ok(json!({ "ok": true }).to_string())
}

pub fn logout_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let id = value["id"].as_str().ok_or("id is missing")?;
    let agent = AGENTS
        .iter()
        .find(|p| p.id == id)
        .ok_or_else(|| format!("no provider named {id}"))?;
    if agent.logout.is_empty() {
        return Err(format!("the page cannot sign out of {}", agent.name));
    }
    let bin = agent
        .bins
        .iter()
        .find_map(|name| find_bin(name))
        .ok_or_else(|| format!("cannot find the {} CLI on this computer", agent.name))?;
    let (ok, _) = run_capped(Spec::new(bin).args(agent.logout), Duration::from_secs(20))?;
    Ok(json!({ "ok": ok }).to_string())
}
