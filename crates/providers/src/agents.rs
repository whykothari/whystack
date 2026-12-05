use whystack_base::whystack_folders::state_dir;
use whystack_base::run_program::{self, Spec};
use whystack_stack::find_stack::{home, short};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub use crate::adapters::{AGENTS, Agent, Install};

#[cfg(test)]
mod tests;

pub fn search_dirs() -> Vec<PathBuf> {
    let mut dirs = run_program::path_dirs();
    if let Some(h) = home() {
        dirs.push(h.join(".local/bin"));
        dirs.push(h.join(".grok/bin"));
    }
    dirs.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    dirs
}

pub fn search_path() -> std::ffi::OsString {
    std::env::join_paths(search_dirs()).unwrap_or_default()
}

pub fn find_bin(name: &str) -> Option<PathBuf> {
    run_program::find_in(name, &search_dirs())
}

pub fn run_capped(spec: &mut Spec, limit: Duration) -> Result<(bool, String), String> {
    let out = run_program::run(spec.limit(limit))?;
    Ok((out.ok, out.stdout))
}

pub fn run_capped_all(spec: &mut Spec, limit: Duration) -> Result<(bool, String), String> {
    let out = run_program::run(spec.limit(limit).with_stderr())?;
    Ok((out.ok, out.all()))
}

pub fn version(bin: &Path) -> Option<String> {
    let (ok, text) = run_capped(Spec::new(bin).arg("--version"), Duration::from_secs(5)).ok()?;
    let line = text
        .lines()
        .find(|l| !l.trim().is_empty())?
        .trim()
        .to_string();
    (ok && line.len() <= 80).then_some(line)
}

pub fn auth(id: &str, bin: &Path) -> Value {
    crate::adapters::acts(id).auth(bin)
}

pub fn checks_login(id: &str) -> bool {
    crate::adapters::acts(id).checks_login()
}

pub fn install_command(id: &str) -> Option<(&'static str, Install)> {
    AGENTS
        .iter()
        .find(|a| a.id == id && a.install != Install::None)
        .map(|a| (a.name, a.install))
}

pub fn status(agent: &Agent, row: &Value) -> (&'static str, Option<String>) {
    if row["path"].is_null() && row["app"].is_null() {
        return ("missing", None);
    }
    let bin = agent.bins.first().copied().unwrap_or_default();
    if !row["path"].is_null() && row["version"].is_null() {
        return (
            "warning",
            Some(format!("{bin} --version failed, so the CLI may not work.")),
        );
    }
    let checked = checks_login(agent.id);
    match (row["auth"]["state"].as_str(), agent.login_command()) {
        (Some("signed_out"), Some(login)) => (
            "error",
            Some(format!("{} is not signed in. Run {login}.", agent.name)),
        ),
        (Some("unknown"), Some(_)) if checked => (
            "warning",
            Some("The sign-in check failed or took too long.".to_string()),
        ),
        _ => ("ready", None),
    }
}

pub fn app_path(names: &[&str]) -> Option<PathBuf> {
    let mut roots = vec![PathBuf::from("/Applications")];
    if let Some(h) = home() {
        roots.push(h.join("Applications"));
    }
    roots
        .iter()
        .flat_map(|root| names.iter().map(move |name| root.join(name)))
        .find(|path| path.is_dir())
}

pub fn detect(agent: &Agent, home: &Path) -> Value {
    let app = app_path(agent.apps);
    let bin = agent.bins.iter().find_map(|name| {
        find_bin(name).or_else(|| {
            let inside = app.as_ref()?.join("Contents/Resources/app/bin").join(name);
            inside.is_file().then_some(inside)
        })
    });
    let config = (!agent.config.is_empty())
        .then(|| home.join(agent.config))
        .filter(|dir| dir.is_dir());
    json!({
        "id": agent.id,
        "company": agent.company,
        "name": agent.name,
        "bin": agent.bins.first(),
        "path": bin.as_deref().map(short),
        "version": bin.as_deref().and_then(version),
        "auth": bin.as_deref().map(|b| auth(agent.id, b)),
        "app": app.as_deref().map(short),
        "config": config.as_deref().map(short),
        "mcp": agent.mcp,
        "mcpCheck": crate::mcp::check_kind(agent.id),
        "acp": (!agent.acp.is_empty()).then_some(agent.acp),
        "install": agent.install.line(),
        "site": (!agent.site.is_empty()).then_some(agent.site),
        "login": agent.login_command(),
        "logout": !agent.logout.is_empty(),
        "usage": crate::usage::has_logs(agent.id),
    })
}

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

pub fn seconds_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

pub fn cache_file() -> Result<PathBuf, String> {
    Ok(state_dir()?.join("providers.json"))
}

pub fn keep_last_good(row: &mut Value, last: Option<&Value>) {
    let Some(last) = last else { return };
    let checked = |r: &Value| {
        matches!(
            r["auth"]["state"].as_str(),
            Some("signed_in" | "signed_out")
        )
    };
    let failed =
        row["auth"]["state"] == "unknown" && checks_login(row["id"].as_str().unwrap_or(""));
    if failed && checked(last) && last["retained"] != true && row["path"] == last["path"] {
        row["auth"] = last["auth"].clone();
        row["retained"] = json!(true);
        row["status"] = json!("warning");
        row["message"] =
            json!("The last sign-in check failed. This shows the result of the check before it.");
    }
}

pub fn save(path: &Path, text: &str) -> Result<(), String> {
    save_with(path, text, None)
}

pub fn save_with(path: &Path, text: &str, mode: Option<u32>) -> Result<(), String> {
    let dir = path.parent().ok_or("the cache file has no folder")?;
    fs::create_dir_all(dir).map_err(|e| format!("cannot make {}: {e}", short(dir)))?;
    whystack_base::safe_write::write(path, text, mode).map_err(|e| format!("cannot save {}: {e}", short(path)))
}

pub fn load(path: &Path) -> Option<Value> {
    fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
}

pub fn saved() -> Option<Value> {
    let text = fs::read_to_string(cache_file().ok()?).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn providers_json(fresh: bool) -> Result<String, String> {
    let file = cache_file()?;
    let saved = load(&file);
    if !fresh && let Some(mut saved) = saved.clone() {
        crate::connected::after_read(&saved);
        crate::connected::annotate(&mut saved);
        saved["cached"] = json!(true);
        saved["jobs"] = json!(login_jobs());
        return Ok(saved.to_string());
    }
    let last: Vec<Value> = saved
        .as_ref()
        .and_then(|s| s["companies"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|c| c["products"].as_array())
        .flatten()
        .cloned()
        .collect();
    let home = home().ok_or("cannot find your home folder")?;
    let rows: Vec<Value> = thread::scope(|scope| {
        let handles: Vec<_> = AGENTS
            .iter()
            .map(|p| {
                let home = &home;
                scope.spawn(move || {
                    let mut row = detect(p, home);
                    let (state, message) = status(p, &row);
                    row["status"] = json!(state);
                    row["message"] = json!(message);
                    row
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or(Value::Null))
            .collect()
    });
    let mut companies: Vec<(String, Vec<Value>)> = Vec::new();
    for mut row in rows {
        let before = last.iter().find(|l| l["id"] == row["id"]);
        keep_last_good(&mut row, before);
        let name = row["company"].as_str().unwrap_or("").to_string();
        match companies.iter_mut().find(|(n, _)| *n == name) {
            Some((_, products)) => products.push(row),
            None => companies.push((name, vec![row])),
        }
    }
    let companies: Vec<Value> = companies
        .into_iter()
        .map(|(name, products)| json!({ "name": name, "products": products }))
        .collect();
    let mut result = json!({ "companies": companies, "checkedAt": seconds_now() });
    if let Err(e) = save(&file, &result.to_string()) {
        result["saveError"] = json!(e);
    }
    crate::connected::after_read(&result);
    crate::connected::annotate(&mut result);
    result["cached"] = json!(false);
    result["jobs"] = json!(login_jobs());
    Ok(result.to_string())
}
