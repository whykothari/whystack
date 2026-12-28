use super::*;

pub fn run_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let id = value["id"].as_str().ok_or("id is missing")?.to_string();
    let home = home().ok_or("cannot find your home folder")?;
    let info = brew_info(&home).unwrap_or(Value::Null);
    let item = items(&home, &cask_apps(&info))
        .into_iter()
        .find(|i| i.id == id)
        .ok_or_else(|| format!("no provider CLI or app named {id}"))?;
    let own = self_updating_cask(&info, &item.source).then(|| own_versions(&info, &item));
    if let Some((Some(installed), Some(latest))) = &own
        && !newer(latest, installed)
    {
        return Err(format!(
            "{} is at {installed} already, the newest version that Homebrew knows. Check again.",
            item.name
        ));
    }
    let (mut command, _) = update_command(&item).ok_or_else(|| format!("whystack cannot update {}", item.name))?;
    let busy = format!("{} is updating already", item.name);
    let (name, lane) = (item.name.clone(), lane(&item.source, &id));
    let job = id.clone();
    let task: Task = Box::new(move || {
        let (mut state, mut output) = match run_job(&job, &mut command) {
            Ok((true, text)) => ("done", tail(&text)),
            Ok((false, text)) => ("failed", tail(&text)),
            Err(e) => ("failed", e),
        };
        if state == "done"
            && let Some((_, Some(latest))) = &own
            && let Source::Cask(token) = &item.source
        {
            let now = if item.kind == "app" { app_version(&item.path) } else { cli_version(&item.path) };
            if let Some(at) = &now
                && newer(latest, at)
            {
                state = "failed";
                output.push_str(&format!(
                    "\nHomebrew did not update {}: it is still at {at}. Run brew reinstall --cask {token}",
                    item.name
                ));
            }
        }
        (state, output)
    });
    enqueue(&id, &name, lane, task, busy)?;
    Ok(json!({ "ok": true }).to_string())
}

pub fn install_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let id = value["id"].as_str().ok_or("id is missing")?;
    if let Some(acp) = id.strip_prefix("acp-") {
        return crate::agents::acp_registry::enqueue_install(acp);
    }
    let (name, install) = install_command(id).ok_or_else(|| format!("whystack has no install command for {id}"))?;
    let provider = AGENTS.iter().find(|p| p.id == id).ok_or("no such provider")?;
    if provider.bins.iter().any(|b| find_bin(b).is_some()) {
        return Err(format!("{name} is on this computer already. Update it instead."));
    }
    let command = install.command().ok_or("whystack has no install command for this agent")?;
    enqueue_command(id, name, &command)
}

pub fn enqueue_command(id: &str, name: &str, command: &[&str]) -> Result<String, String> {
    let (program, args) = command.split_first().ok_or("the install command is empty")?;
    let bin = find_bin(program).ok_or_else(|| {
        let first = match *program {
            "npm" => "Node.js",
            "brew" => "Homebrew",
            other => other,
        };
        format!("{name} installs with {program}, and {program} is not on this computer. Install {first} first.")
    })?;
    let mut spec = Spec::new(bin);
    spec.args(args).env("PATH", search_path());
    let job = format!("install:{id}");
    let task_id = job.clone();
    let task: Task = Box::new(move || match run_job(&task_id, &mut spec) {
        Ok((true, text)) => ("done", tail(&text)),
        Ok((false, text)) => ("failed", tail(&text)),
        Err(e) => ("failed", e),
    });
    enqueue(&job, name, install_lane(program), task, format!("{name} is installing already"))?;
    Ok(json!({ "ok": true }).to_string())
}
