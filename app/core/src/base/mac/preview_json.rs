use super::*;

pub fn preview_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let (project, args) = mode_args(&value)?;
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    crate::modediff::preview(&project, || dry_run(&repo::lock_for(&args)?, &args))
}

pub fn dry_run(lock: &repo::RunLock, args: &[&str]) -> Result<(String, String), String> {
    let mut args = args.to_vec();
    args.insert(1, "--dry-run");
    match repo::whystack_split_held(lock, &args)? {
        (true, out, err) => Ok((out, err)),
        (false, _, err) => Err(err),
    }
}

pub fn mode_args(value: &Value) -> Result<(PathBuf, Vec<String>), String> {
    let dir = value["dir"].as_str().ok_or("dir is missing")?;
    let role = value["role"].as_str().ok_or("role is missing")?;
    let project = project_dir(dir).or_else(|known| {
        crate::workspace::workspace_project(dir).map_err(|e| format!("{known}, and {e}"))
    })?;
    if role != "none" && !use_names()?.iter().any(|n| n == role) {
        return Err(format!("no mode named {role}"));
    }
    let full = project.display().to_string();
    if value["check"].as_bool() == Some(true) {
        return Ok((
            project,
            vec!["mode".into(), "--check".into(), role.into(), full],
        ));
    }
    let yes_for = match &value["yesFor"] {
        Value::Null => None,
        Value::String(sum) if !sum.is_empty() && sum.chars().all(|c| c.is_ascii_hexdigit()) => {
            Some(sum.as_str())
        }
        _ => return Err("yesFor is not the sum from the check".into()),
    };
    let off = match &value["mcpOff"] {
        Value::Null => None,
        Value::Array(names)
            if names
                .iter()
                .all(|n| n.as_str().is_some_and(|s| !s.is_empty())) =>
        {
            Some(Value::Array(names.clone()).to_string())
        }
        _ => return Err("mcpOff is not a list of server names".into()),
    };
    let mut args = vec!["mode".to_string()];
    if value["onlyMode"].as_bool() == Some(true) {
        args.push("--only-mode".into());
    } else if let Some(sum) = yes_for {
        args.extend(["--yes-for".to_string(), sum.to_string()]);
    }
    args.extend([role.to_string(), full]);
    if let Some(off) = off {
        args.extend(["--mcp-off".to_string(), off]);
    }
    Ok((project, args))
}

pub fn project_dir(dir: &str) -> Result<PathBuf, String> {
    let project = projects()?
        .into_iter()
        .find(|p| short(&p.dir) == dir)
        .ok_or_else(|| format!("whystack does not know the project {dir}"))?;
    if !project.dir.is_dir() {
        return Err(format!("{dir} is not on this computer any more"));
    }
    Ok(project.dir)
}

pub fn run_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    match value["command"].as_str() {
        Some("status") => repo::whystack(&["status"]),
        Some("log") => repo::whystack(&["log"]),
        Some("link") => repo::whystack(&["link"]),
        _ => Err("unknown command".to_string()),
    }
}
