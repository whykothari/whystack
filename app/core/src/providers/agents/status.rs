use super::*;

pub fn status(provider: &Provider, row: &Value) -> (&'static str, Option<String>) {
    if row["path"].is_null() && row["app"].is_null() {
        return ("missing", None);
    }
    let bin = provider.bins.first().copied().unwrap_or_default();
    if !row["path"].is_null() && row["version"].is_null() {
        return (
            "warning",
            Some(format!("{bin} --version failed, so the CLI may not work.")),
        );
    }
    let checked = checks_login(provider.id);
    match (row["auth"]["state"].as_str(), login_command(provider)) {
        (Some("signed_out"), Some(login)) => (
            "error",
            Some(format!("{} is not signed in. Run {login}.", provider.name)),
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

pub fn detect(provider: &Provider, home: &Path) -> Value {
    let app = app_path(provider.apps);
    let bin = provider.bins.iter().find_map(|name| {
        find_bin(name).or_else(|| {
            let inside = app.as_ref()?.join("Contents/Resources/app/bin").join(name);
            inside.is_file().then_some(inside)
        })
    });
    let config = (!provider.config.is_empty())
        .then(|| home.join(provider.config))
        .filter(|dir| dir.is_dir());
    json!({
        "id": provider.id,
        "company": provider.company,
        "name": provider.name,
        "bin": provider.bins.first(),
        "path": bin.as_deref().map(short),
        "version": bin.as_deref().and_then(version),
        "auth": bin.as_deref().map(|b| auth(provider.id, b)),
        "app": app.as_deref().map(short),
        "config": config.as_deref().map(short),
        "mcp": provider.mcp,
        "mcpCheck": crate::mcp::check_kind(provider.id),
        "acp": (!provider.acp.is_empty()).then_some(provider.acp),
        "install": (!provider.install.is_empty()).then_some(provider.install),
        "site": (!provider.site.is_empty()).then_some(provider.site),
        "login": login_command(provider),
        "logout": logout_args(provider.id).is_some(),
        "usage": crate::usage::has_logs(provider.id),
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
    let provider = PROVIDERS
        .iter()
        .find(|p| p.id == id)
        .ok_or_else(|| format!("no provider named {id}"))?;
    let args = login_args(provider.id)
        .ok_or_else(|| format!("the page cannot sign in to {}", provider.name))?;
    let bin = provider
        .bins
        .iter()
        .find_map(|name| find_bin(name))
        .ok_or_else(|| format!("cannot find the {} CLI on this computer", provider.name))?;
    let mut jobs = LOGINS.lock().unwrap_or_else(|p| p.into_inner());
    if jobs
        .iter()
        .any(|j| j.id == provider.id && j.state == "waiting")
    {
        return Err(format!(
            "a sign-in to {} already waits for the browser",
            provider.name
        ));
    }
    let child = Command::new(bin)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot start the sign-in: {e}"))?;
    jobs.retain(|j| j.id != provider.id);
    jobs.push(LoginJob {
        id: provider.id,
        child,
        started: Instant::now(),
        state: "waiting",
    });
    Ok(json!({ "ok": true }).to_string())
}

pub fn logout_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let id = value["id"].as_str().ok_or("id is missing")?;
    let provider = PROVIDERS
        .iter()
        .find(|p| p.id == id)
        .ok_or_else(|| format!("no provider named {id}"))?;
    let args = logout_args(provider.id)
        .ok_or_else(|| format!("the page cannot sign out of {}", provider.name))?;
    let bin = provider
        .bins
        .iter()
        .find_map(|name| find_bin(name))
        .ok_or_else(|| format!("cannot find the {} CLI on this computer", provider.name))?;
    let (ok, _) = run_capped(Command::new(bin).args(args), Duration::from_secs(20))?;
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
    crate::atomic::write(path, text, mode).map_err(|e| format!("cannot save {}: {e}", short(path)))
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
        let handles: Vec<_> = PROVIDERS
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
