use super::mode::ModeAsk;
use super::{Job, Plan};
use whystack_projects::project::project_dir;
use whystack_stack::repo;
use whystack_stack::roles::mode_names;
use serde_json::{Value, json};
use std::path::PathBuf;

pub fn forget_gone_worktrees() {
    let gone = whystack_base::database::open().is_ok_and(|db| super::forget::any_gone(&db));
    if gone {
        let _ = super::apply(&Job::Forget { quiet: true }, None);
    }
}
pub fn preview_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let (project, ask) = mode_ask(&value)?;
    let plan = super::plan(&Job::Mode(ask), true)?;
    crate::modediff::preview(&project, || plan_lines(&plan))
}

pub fn plan_lines(plan: &Plan) -> Result<(String, String), String> {
    let output = super::lines(&plan.out);
    match &plan.error {
        Some(e) => Err(format!("{output}\nwhystack: {e}").trim_start().to_string()),
        None => Ok((super::report(plan).join("\n"), output)),
    }
}

pub fn mode_ask(value: &Value) -> Result<(PathBuf, ModeAsk), String> {
    let dir = value["dir"].as_str().ok_or("dir is missing")?;
    let role = value["role"].as_str().ok_or("role is missing")?;
    let project = project_dir(dir).or_else(|known| {
        whystack_projects::workspace::workspace_project(dir).map_err(|e| format!("{known}, and {e}"))
    })?;
    if role != "none" && !mode_names(&whystack_stack::find_stack::stack()?)?.iter().any(|n| n == role) {
        return Err(format!("no mode named {role}"));
    }
    let mut ask = ModeAsk {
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
pub fn run_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    match value["command"].as_str() {
        Some("status") => repo::whystack(&["status"]),
        Some("log") => repo::whystack(&["log"]),
        Some("link") => {
            let _held = repo::stack_writer()?;
            let done = super::apply(&Job::Link { dry: false }, None);
            Ok(json!({ "ok": done.ok, "output": super::lines(&done.out) }).to_string())
        }
        _ => Err("unknown command".to_string()),
    }
}

pub fn use_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let (project, ask) = mode_ask(&value)?;
    let _held = repo::stack_writer()?;
    let job = Job::Mode(ask.clone());
    if ask.check {
        let plan = super::plan(&job, false)?;
        let mut output = super::lines(&plan.out);
        if let Some(e) = &plan.error {
            output.push_str(&format!("\nwhystack: {e}"));
        }
        return Ok(json!({ "ok": plan.error.is_none(), "output": output }).to_string());
    }
    let mut ask = ask;
    ask.check = false;
    let fresh = super::plan(&job, true)?;
    if let Some(seen) = value["stamp"].as_str()
        && !crate::modediff::same_as_preview(&project, seen, || plan_lines(&fresh))?
    {
        return Ok(
            json!({ "ok": false, "stale": true, "output": crate::modediff::STALE }).to_string(),
        );
    }
    crate::modediff::record(&project, value["stamp"].as_str(), || {
        if whystack_base::database::open().is_ok_and(|db| super::forget::any_gone(&db)) {
            let _ = super::apply(&Job::Forget { quiet: false }, None);
        }
        let done = super::apply(&Job::Mode(ask), Some(&fresh.sum));
        let output = if done.stale {
            crate::modediff::STALE.to_string()
        } else {
            super::lines(&done.out)
        };
        Ok(json!({ "ok": done.ok, "stale": done.stale, "output": output }).to_string())
    })
}
