use super::*;
use crate::agents::{find_bin, search_path};
use crate::updates::{Task, enqueue, npm_lane, npm_prefix, run_job, tail};
use whystack_base::run_program::Spec;

pub(crate) fn enqueue_install(id: &str) -> Result<String, String> {
    if !valid_id(id) {
        return Err("invalid ACP id".to_string());
    }
    let saved = registry(None)?;
    let agent = saved["agents"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|a| a["id"] == id)
        .ok_or_else(|| format!("no ACP agent named {id}"))?;
    let name = agent["name"].as_str().unwrap_or(id);
    let job = format!("install:acp-{id}");
    let task_id = job.clone();
    let plan = way(agent).ok_or_else(|| format!("whystack cannot install {name}"))?;
    let lane = match plan {
        Way::Npm(_) => npm_lane(npm_prefix()),
        Way::Uv(_) => "uv".to_string(),
        Way::Binary(_) => "acp-binary".to_string(),
    };
    let task: Task = match plan {
        Way::Binary(_) => {
            let agent = agent.clone();
            let home = home().ok_or("cannot find your home folder")?;
            Box::new(move || match binary::download(&home, &agent, &task_id) {
                Ok(path) => ("done", short(&path)),
                Err(e) => ("failed", e),
            })
        }
        Way::Npm(spec) | Way::Uv(spec) => {
            let (program, args) = if matches!(plan, Way::Npm(_)) {
                ("npm", ["install", "-g", spec])
            } else {
                ("uv", ["tool", "install", spec])
            };
            let bin = find_bin(program).ok_or_else(|| format!("{name} needs {program}. Install {program} first."))?;
            let mut command = Spec::new(bin);
            command.args(args).env("PATH", search_path());
            Box::new(move || match run_job(&task_id, &mut command) {
                Ok((true, text)) => ("done", tail(&text)),
                Ok((false, text)) => ("failed", tail(&text)),
                Err(e) => ("failed", e),
            })
        }
    };
    enqueue(&job, name, lane, task, format!("{name} is installing already"))?;
    Ok(json!({"ok": true}).to_string())
}
