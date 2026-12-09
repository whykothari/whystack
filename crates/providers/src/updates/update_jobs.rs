use super::*;

pub fn check_json() -> Result<String, String> {
    let home = home().ok_or("cannot find your home folder")?;
    let info = brew_info(&home).unwrap_or(Value::Null);
    let list = items(&home, &cask_apps(&info));
    let claude_npm = find_bin("npm").and_then(|npm| {
        let real = fs::canonicalize(npm).ok()?;
        match source_of(&real, &home) {
            Source::Npm(prefix, _) => Some(prefix),
            _ => None,
        }
    });
    let rows: Vec<Value> = thread::scope(|scope| {
        let handles: Vec<_> = list
            .iter()
            .map(|item| {
                let info = &info;
                let claude_npm = &claude_npm;
                scope.spawn(move || {
                    let self_updating = self_updating_cask(info, &item.source);
                    let with_cask = |installed: Option<String>| {
                        (
                            installed.clone(),
                            at_least(cask_latest(info, item), &installed),
                        )
                    };
                    let (installed, latest) = match &item.source {
                        _ if self_updating => own_versions(info, item),
                        Source::Formula(_) | Source::Cask(_) => brew_versions(info, &item.source),
                        Source::Npm(prefix, package) => {
                            (npm_installed(prefix, package), npm_latest(prefix, package))
                        }
                        Source::ClaudeNative => (
                            cli_version(&item.path),
                            claude_npm
                                .as_ref()
                                .and_then(|p| npm_latest(p, "@anthropic-ai/claude-code")),
                        ),
                        Source::MuseLauncher => (muse_installed(&item.path), muse_latest()),
                        Source::SelfApp | Source::SiteCask(_) => with_cask(app_version(&item.path)),
                        Source::CursorNative | Source::SelfCli(_) => {
                            with_cask(cli_version(&item.path))
                        }
                        _ => (cli_version(&item.path), None),
                    };
                    let why = if self_updating {
                        Some("It updates itself, so Homebrew does not know its version.")
                    } else {
                        note(&item.source)
                    };
                    let outdated =
                        matches!((&latest, &installed), (Some(l), Some(i)) if newer(l, i));
                    json!({
                        "id": item.id,
                        "name": item.name,
                        "kind": item.kind,
                        "withCli": item.with_cli,
                        "path": short(&item.path),
                        "source": source_name(&item.source),
                        "installed": installed,
                        "latest": latest,
                        "outdated": outdated,
                        "command": update_command(item).map(|(_, text)| text),
                        "changelog": changelog(item),
                        "site": site(item),
                        "note": why,
                    })
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or(Value::Null))
            .collect()
    });
    Ok(json!({
        "items": rows,
        "brew": !info.is_null(),
        "jobs": jobs(),
        "whystack": env!("CARGO_PKG_VERSION"),
    })
    .to_string())
}

pub struct Job {
    pub id: String,
    pub name: String,
    pub lane: String,
    pub state: &'static str,
    pub output: String,
    pub started: u64,
    pub pgid: Option<u32>,
    pub spawned: Option<u64>,
    pub confirm: bool,
    pub orphan: bool,
}

impl job_queue::Slot for Job {
    fn lane(&self) -> &str {
        &self.lane
    }

    fn state(&self) -> job_queue::State {
        match self.state {
            _ if self.confirm => job_queue::State::Blocked,
            "running" => job_queue::State::Running,
            "queued" => job_queue::State::Queued,
            _ => job_queue::State::Done,
        }
    }
}

pub type Task = Box<dyn FnOnce() -> (&'static str, String) + Send>;

pub static JOBS: Mutex<Vec<Job>> = Mutex::new(Vec::new());
pub static TASKS: Mutex<Vec<(String, Task)>> = Mutex::new(Vec::new());
pub static LOADED: Once = Once::new();

pub const CUT_SHORT: &str = "whystack-ui stopped during this update, so the result is unknown. The installer may still be running. Wait a few minutes, then check again.";
pub const NOT_STARTED: &str =
    "whystack-ui closed before this update started. Start the update again.";
pub const CANCELLED: &str = "You cancelled the update before it started.";

pub fn lane(source: &Source, id: &str) -> String {
    match source {
        Source::Formula(_) | Source::Cask(_) | Source::SiteCask(_) => "brew".to_string(),
        Source::Npm(prefix, _) => format!("npm:{}", prefix.display()),
        _ => id.to_string(),
    }
}

pub fn install_lane(install: Install, job: &str) -> String {
    match install {
        Install::Npm(_) => npm_lane(npm_prefix()),
        _ => job.to_string(),
    }
}

pub fn npm_prefix() -> Option<PathBuf> {
    let mut command = Spec::new(find_bin("npm")?);
    command.args(["prefix", "-g"]).env("PATH", search_path());
    let text = run_capped(&mut command, QUERY_LIMIT)
        .ok()
        .filter(|(ok, _)| *ok)?
        .1;
    Some(PathBuf::from(text.trim()))
}

pub fn npm_lane(prefix: Option<PathBuf>) -> String {
    prefix
        .filter(|p| !p.as_os_str().is_empty())
        .map(|p| fs::canonicalize(&p).unwrap_or(p))
        .map_or_else(|| "npm".to_string(), |p| format!("npm:{}", p.display()))
}

pub fn read_jobs(text: &str) -> Vec<Job> {
    let value: Value = serde_json::from_str(text).unwrap_or(Value::Null);
    value["jobs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|j| {
            let output = j["output"].as_str().unwrap_or("").to_string();
            let (state, output) = match j["state"].as_str()? {
                "done" => ("done", output),
                "failed" => ("failed", output),
                "cancelled" => ("cancelled", output),
                "queued" => ("failed", NOT_STARTED.to_string()),
                _ => ("failed", CUT_SHORT.to_string()),
            };
            let confirm = output == CUT_SHORT;
            Some(Job {
                id: j["id"].as_str()?.to_string(),
                name: j["name"].as_str().unwrap_or("").to_string(),
                lane: j["lane"].as_str().unwrap_or("").to_string(),
                state,
                output,
                started: j["started"].as_u64().unwrap_or(0),
                pgid: None,
                spawned: None,
                confirm,
                orphan: false,
            })
        })
        .collect()
}

pub fn job_list() -> MutexGuard<'static, Vec<Job>> {
    LOADED.call_once(|| {
        let saved = load_saved();
        JOBS.lock().unwrap_or_else(|p| p.into_inner()).extend(saved);
    });
    JOBS.lock().unwrap_or_else(|p| p.into_inner())
}

pub fn tasks() -> MutexGuard<'static, Vec<(String, Task)>> {
    TASKS.lock().unwrap_or_else(|p| p.into_inner())
}

pub fn jobs_value(list: &[Job]) -> Vec<Value> {
    list.iter()
        .map(|j| {
            json!({ "id": j.id, "name": j.name, "lane": j.lane, "state": j.state, "output": j.output, "started": j.started, "confirm": j.confirm })
        })
        .collect()
}

pub fn jobs() -> Vec<Value> {
    for lane in settle_orphans() {
        next(&lane);
    }
    jobs_value(&job_list())
}

pub fn jobs_json() -> Result<String, String> {
    Ok(json!({ "jobs": jobs() }).to_string())
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis().try_into().unwrap_or(u64::MAX))
}

pub fn enqueue(id: &str, name: &str, lane: String, task: Task, busy: String) -> Result<(), String> {
    {
        let mut list = job_list();
        if list
            .iter()
            .any(|j| j.id == id && matches!(j.state, "queued" | "running"))
        {
            return Err(busy);
        }
        if job_queue::blocked(&list, &lane) {
            return Err(CONFIRM_FIRST.to_string());
        }
        list.retain(|j| j.id != id);
        list.push(Job {
            id: id.to_string(),
            name: name.to_string(),
            lane: lane.clone(),
            state: "queued",
            output: String::new(),
            started: 0,
            pgid: None,
            spawned: None,
            confirm: false,
            orphan: false,
        });
        tasks().push((id.to_string(), task));
        save(&list);
    }
    next(&lane);
    Ok(())
}

pub fn next(lane: &str) {
    let mut list = job_list();
    let Some(job) = job_queue::next(&list, lane).and_then(|at| list.get_mut(at)) else {
        return;
    };
    let mut queue = tasks();
    let Some(at) = queue.iter().position(|(id, _)| *id == job.id) else {
        return;
    };
    let (id, task) = queue.remove(at);
    drop(queue);
    job.state = "running";
    job.started = now_ms();
    save(&list);
    drop(list);
    let lane = lane.to_string();
    thread::spawn(move || {
        let (state, output) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(task))
            .unwrap_or_else(|_| ("failed", "The update stopped with an error.".to_string()));
        finish(&id, state, output);
        next(&lane);
    });
}

pub fn finish(id: &str, state: &'static str, output: String) {
    let mut list = job_list();
    if let Some(job) = list.iter_mut().find(|j| j.id == id) {
        job.state = state;
        job.output = if state == "failed" && brew_locked(&output) {
            format!("{output}\n{BREW_LOCKED}")
        } else {
            output
        };
    }
    save(&list);
}

pub const BREW_LOCKED: &str = "Error: Another Homebrew process is blocking this update. It may be an update whystack-ui started before restarting. Wait for it to finish, then click Retry.";

pub fn brew_locked(output: &str) -> bool {
    [
        "`brew update` process is already running",
        "process has already locked",
        "Homebrew update process is already in progress",
    ]
    .iter()
    .any(|m| output.contains(m))
}

pub fn cancel_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let id = value["id"].as_str().ok_or("id is missing")?;
    let mut list = job_list();
    let job = list
        .iter_mut()
        .find(|j| j.id == id)
        .ok_or_else(|| format!("No queued update for {id}."))?;
    match job.state {
        "queued" => {
            job.state = "cancelled";
            job.output = CANCELLED.to_string();
            tasks().retain(|(t, _)| t != id);
            save(&list);
            Ok(json!({ "ok": true }).to_string())
        }
        "running" => Err(format!(
            "You cannot cancel the update for {} because it has started. Stopping an install midway can break the program.",
            job.name
        )),
        _ => Err(format!("No queued update for {}.", job.name)),
    }
}

pub fn tail(text: &str) -> String {
    let count = text.chars().count();
    text.chars()
        .skip(count.saturating_sub(TAIL_CHARS))
        .collect()
}
