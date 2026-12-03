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
    let (name, line) =
        install_command(id).ok_or_else(|| format!("whystack has no install command for {id}"))?;
    let provider = PROVIDERS
        .iter()
        .find(|p| p.id == id)
        .ok_or("no such provider")?;
    if provider.bins.iter().any(|b| find_bin(b).is_some()) {
        return Err(format!(
            "{name} is on this computer already. Update it instead."
        ));
    }
    if line.starts_with("npm ") && find_bin("npm").is_none() {
        return Err(format!(
            "{name} installs with npm, and npm is not on this computer. Install Node.js first."
        ));
    }
    let job = format!("install:{id}");
    let task_id = job.clone();
    let task: Task = Box::new(move || {
        let ran = install_spec(line).and_then(|(mut spec, script)| {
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
        install_lane(line, &job),
        task,
        format!("{name} is installing already"),
    )?;
    Ok(json!({ "ok": true }).to_string())
}

pub fn install_parts(line: &str) -> Result<InstallParts, String> {
    let words: Vec<&str> = line.split_whitespace().collect();
    if let ["npm", "install", "-g", package] = words.as_slice() {
        return Ok(InstallParts::Npm(package.to_string()));
    }
    if words.ends_with(&["|", "bash"]) && words.first() == Some(&"curl") {
        let url = words
            .iter()
            .find(|w| w.starts_with("https://"))
            .ok_or("the install line has no https URL")?;
        return Ok(InstallParts::Script(url.to_string()));
    }
    Err(format!("whystack cannot run the install line {line}"))
}

#[derive(Debug, PartialEq)]
pub enum InstallParts {
    Npm(String),
    Script(String),
}

pub fn install_spec(line: &str) -> Result<(Spec, Option<PathBuf>), String> {
    match install_parts(line)? {
        InstallParts::Npm(package) => {
            let npm = find_bin("npm").ok_or("npm is not on this computer")?;
            let mut spec = Spec::new(npm);
            spec.args(["install", "-g", &package])
                .env("PATH", search_path());
            Ok((spec, None))
        }
        InstallParts::Script(url) => {
            let body = crate::web::get_text(&url, MAX_SCRIPT, Duration::from_secs(60))?;
            let dir = crate::mac::state_dir()?;
            fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let tag: String = crate::vault::random(8)?.iter().map(|b| format!("{b:02x}")).collect();
            let file = dir.join(format!("install-{}-{tag}.sh", std::process::id()));
            crate::atomic::write(&file, body, Some(0o600)).map_err(|e| e.to_string())?;
            let mut spec = Spec::new("/bin/bash");
            spec.arg(&file).env("PATH", search_path());
            Ok((spec, Some(file)))
        }
    }
}

pub const MAX_SCRIPT: u64 = 1024 * 1024;
