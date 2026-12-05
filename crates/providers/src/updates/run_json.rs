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
    let (mut command, _) =
        update_command(&item).ok_or_else(|| format!("whystack cannot update {}", item.name))?;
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
            let now = if item.kind == "app" {
                app_version(&item.path)
            } else {
                cli_version(&item.path)
            };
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
    let (name, install) =
        install_command(id).ok_or_else(|| format!("whystack has no install command for {id}"))?;
    let provider = AGENTS
        .iter()
        .find(|p| p.id == id)
        .ok_or("no such provider")?;
    if provider.bins.iter().any(|b| find_bin(b).is_some()) {
        return Err(format!(
            "{name} is on this computer already. Update it instead."
        ));
    }
    if matches!(install, Install::Npm(_)) && find_bin("npm").is_none() {
        return Err(format!(
            "{name} installs with npm, and npm is not on this computer. Install Node.js first."
        ));
    }
    let job = format!("install:{id}");
    let task_id = job.clone();
    let task: Task = Box::new(move || {
        let ran = install_spec(install).and_then(|(mut spec, script)| {
            let out = run_job(&task_id, &mut spec);
            if let Some(script) = script {
                let _ = fs::remove_file(script);
            }
            out
        });
        match ran {
            Ok((true, text)) => ("done", tail(&text)),
            Ok((false, text)) => ("failed", tail(&text)),
            Err(e) => ("failed", e),
        }
    });
    enqueue(
        &job,
        name,
        install_lane(install, &job),
        task,
        format!("{name} is installing already"),
    )?;
    Ok(json!({ "ok": true }).to_string())
}

pub fn install_spec(install: Install) -> Result<(Spec, Option<PathBuf>), String> {
    match install {
        Install::None => Err("whystack has no install command for this agent".to_string()),
        Install::Npm(package) => {
            let npm = find_bin("npm").ok_or("npm is not on this computer")?;
            let mut spec = Spec::new(npm);
            spec.args(["install", "-g", package])
                .env("PATH", search_path());
            Ok((spec, None))
        }
        Install::Script(url) => {
            let (mut spec, file) = whystack_base::install_script::fetch(url, &whystack_base::whystack_folders::state_dir()?)?;
            spec.env("PATH", search_path());
            Ok((spec, Some(file)))
        }
    }
}
