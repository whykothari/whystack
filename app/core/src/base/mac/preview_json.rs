use super::*;

pub fn preview_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let (project, ask) = mode_ask(&value)?;
    let plan = crate::engine::plan(&crate::engine::Job::Mode(ask), true)?;
    crate::modediff::preview(&project, || plan_lines(&plan))
}

pub fn plan_lines(plan: &crate::engine::Plan) -> Result<(String, String), String> {
    let output = crate::engine::lines(&plan.out);
    match &plan.error {
        Some(e) => Err(format!("{output}\nwhystack: {e}").trim_start().to_string()),
        None => Ok((crate::engine::report(plan).join("\n"), output)),
    }
}

pub fn mode_ask(value: &Value) -> Result<(PathBuf, crate::engine::mode::ModeAsk), String> {
    let dir = value["dir"].as_str().ok_or("dir is missing")?;
    let role = value["role"].as_str().ok_or("role is missing")?;
    let project = project_dir(dir).or_else(|known| {
        crate::workspace::workspace_project(dir).map_err(|e| format!("{known}, and {e}"))
    })?;
    if role != "none" && !use_names()?.iter().any(|n| n == role) {
        return Err(format!("no mode named {role}"));
    }
    let mut ask = crate::engine::mode::ModeAsk {
        name: Some(role.to_string()),
        dir: project.clone(),
        ..Default::default()
    };
    if value["check"].as_bool() == Some(true) {
        ask.check = true;
        return Ok((project, ask));
    }
    ask.yes_for = match &value["yesFor"] {
        Value::Null => None,
        Value::String(sum) if !sum.is_empty() && sum.chars().all(|c| c.is_ascii_hexdigit()) => {
            Some(sum.clone())
        }
        _ => return Err("yesFor is not the sum from the check".into()),
    };
    ask.mcp_off = match &value["mcpOff"] {
        Value::Null => None,
        Value::Array(names) => Some(
            names
                .iter()
                .map(|n| n.as_str().filter(|s| !s.is_empty()).map(str::to_string))
                .collect::<Option<Vec<String>>>()
                .ok_or("mcpOff is not a list of server names")?,
        ),
        _ => return Err("mcpOff is not a list of server names".into()),
    };
    if value["onlyMode"].as_bool() == Some(true) {
        ask.only = true;
        ask.yes_for = None;
    }
    Ok((project, ask))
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
        Some("link") => {
            let _held = repo::stack_writer()?;
            let done = crate::engine::apply(&crate::engine::Job::Link { dry: false }, None);
            Ok(json!({ "ok": done.ok, "output": crate::engine::lines(&done.out) }).to_string())
        }
        _ => Err("unknown command".to_string()),
    }
}
