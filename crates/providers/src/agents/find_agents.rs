use super::*;
use adapters::chat_apps::CHAT_APPS;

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
    let line = text.lines().find(|l| !l.trim().is_empty())?.trim().to_string();
    (ok && line.len() <= 80).then_some(line)
}

pub fn auth(id: &str, bin: &Path) -> Value {
    crate::agents::adapters::acts(id).auth(bin)
}

pub fn checks_login(id: &str) -> bool {
    crate::agents::adapters::acts(id).checks_login()
}

pub fn install_command(id: &str) -> Option<(&'static str, Install)> {
    AGENTS.iter().find(|a| a.id == id && a.install != Install::None).map(|a| (a.name, a.install))
}

pub fn status(agent: &Agent, row: &Value) -> (&'static str, Option<String>) {
    if row["path"].is_null() && row["app"].is_null() {
        return ("missing", None);
    }
    let bin = agent.bins.first().copied().unwrap_or_default();
    if !row["path"].is_null() && row["version"].is_null() {
        return ("warning", Some(format!("{bin} --version failed, so the CLI may not work.")));
    }
    let checked = checks_login(agent.id);
    match (row["auth"]["state"].as_str(), agent.login_command()) {
        (Some("signed_out"), Some(login)) => ("error", Some(format!("{} is not signed in. Run {login}.", agent.name))),
        (Some("unknown"), Some(_)) if checked => {
            ("warning", Some("The sign-in check failed or took too long.".to_string()))
        }
        _ => ("ready", None),
    }
}

pub fn app_path(names: &[&str]) -> Option<PathBuf> {
    let mut roots = vec![PathBuf::from("/Applications")];
    if let Some(h) = home() {
        roots.push(h.join("Applications"));
    }
    roots.iter().flat_map(|root| names.iter().map(move |name| root.join(name))).find(|path| path.is_dir())
}

pub fn agent_bin(agent: &Agent) -> Option<PathBuf> {
    agent.bins.iter().find_map(|name| {
        find_bin(name).or_else(|| {
            let apps = agent.apps.iter().filter_map(|app| app_path(&[app]));
            apps.flat_map(|app| {
                ["app".to_string(), format!("{name}-cli")]
                    .map(|dir| app.join("Contents/Resources").join(dir).join("bin").join(name))
            })
            .find(|inside| inside.is_file())
        })
    })
}

pub fn bin_of(id: &str) -> Option<PathBuf> {
    AGENTS.iter().find(|a| a.id == id).and_then(agent_bin)
}

pub fn detect(agent: &Agent, home: &Path) -> Value {
    let app = app_path(agent.apps);
    let bin = agent_bin(agent);
    let config = (!agent.config.is_empty()).then(|| home.join(agent.config)).filter(|dir| dir.is_dir());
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
        "mcpCheck": crate::mcp_servers::check_kind(agent.id),
        "acp": (!agent.acp.is_empty()).then_some(agent.acp),
        "install": agent.install.line(),
        "site": (!agent.site.is_empty()).then_some(agent.site),
        "login": agent.login_command(),
        "logout": !agent.logout.is_empty(),
        "usage": crate::usage::skill_loads::has_logs(agent.id),
    })
}

fn provider_row(agent: &Agent, mut row: Value) -> Value {
    row["kind"] = json!("agent");
    if let Some(path) = row["app"].as_str()
        && CHAT_APPS.iter().any(|app| Path::new(path).ends_with(app.file))
    {
        let own: Vec<&str> =
            agent.apps.iter().copied().filter(|name| !CHAT_APPS.iter().any(|app| app.file == *name)).collect();
        row["app"] = json!(app_path(&own).as_deref().map(short));
    }
    let (state, message) = status(agent, &row);
    row["status"] = json!(state);
    row["message"] = json!(message);
    row
}

pub fn providers_json(fresh: bool) -> Result<String, String> {
    let file = cache_file()?;
    let saved = load(&file).filter(|read| connected_agents::products(read).any(|p| p["kind"] == "app"));
    if !fresh && let Some(mut saved) = saved.clone() {
        crate::agents::connected_agents::after_read(&saved);
        crate::agents::connected_agents::annotate(&mut saved);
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
        let registry = scope.spawn(acp_registry::found_rows);
        let handles: Vec<_> = AGENTS
            .iter()
            .map(|p| {
                let home = &home;
                scope.spawn(move || provider_row(p, detect(p, home)))
            })
            .collect();
        handles
            .into_iter()
            .filter_map(|h| h.join().ok())
            .chain(CHAT_APPS.iter().map(|app| app.row()))
            .chain(registry.join().unwrap_or_default())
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
    let companies: Vec<Value> =
        companies.into_iter().map(|(name, products)| json!({ "name": name, "products": products })).collect();
    let mut result = json!({ "companies": companies, "checkedAt": seconds_now() });
    if let Err(e) = save(&file, &result.to_string()) {
        result["saveError"] = json!(e);
    }
    crate::agents::connected_agents::after_read(&result);
    crate::agents::connected_agents::annotate(&mut result);
    result["cached"] = json!(false);
    result["jobs"] = json!(login_jobs());
    Ok(result.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chat_apps_do_not_supply_an_agent() {
        let row = provider_row(&AGENTS[0], json!({"app": "~/Applications/Claude.app"}));
        assert!(row["app"].is_null());
        assert_eq!(row["status"], "missing");
        let row = provider_row(&AGENTS[1], json!({"app": "~/Applications/ChatGPT.app"}));
        assert!(!row["app"].as_str().is_some_and(|path| path.ends_with("ChatGPT.app")));
        let row = provider_row(&AGENTS[1], json!({"app": "/Applications/Codex.app"}));
        assert_eq!(row["status"], "ready");
    }
}
