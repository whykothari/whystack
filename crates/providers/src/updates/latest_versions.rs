use super::*;

pub fn refresh_brew_index(brew: &Path, home: &Path) {
    let internal = brew_api(home).join("internal");
    let newest = fs::read_dir(&internal)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.metadata().ok()?.modified().ok())
        .max();
    let age = newest.and_then(|t| SystemTime::now().duration_since(t).ok());
    if age.is_some_and(|a| a < INDEX_AGE) {
        return;
    }
    {
        let mut tried = INDEX_TRIED.lock().unwrap_or_else(|e| e.into_inner());
        if tried.is_some_and(|t| t.elapsed() < INDEX_AGE) {
            return;
        }
        *tried = Some(Instant::now());
    }
    let mut command = Spec::new(brew);
    command
        .args(["update", "--quiet"])
        .env("HOMEBREW_NO_ANALYTICS", "1")
        .env("HOMEBREW_NO_INSTALL_CLEANUP", "1");
    let _ = run_capped(&mut command, Duration::from_secs(60));
}

pub fn cask_latest(info: &Value, item: &Item) -> Option<String> {
    let file = item.path.file_name()?.to_string_lossy().into_owned();
    let token = match &item.source {
        Source::SiteCask(t) => Some(t.as_str()),
        _ => cli_cask(item),
    };
    info["casks"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|c| {
            token.is_some_and(|t| c["token"] == t)
                || (item.kind == "app"
                    && c["artifacts"].as_array().into_iter().flatten().any(|a| {
                        a["app"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .any(|v| v.as_str() == Some(file.as_str()))
                    }))
        })
        .and_then(|c| c["version"].as_str())
        .map(|v| v.split(',').next().unwrap_or(v).to_string())
}

pub fn at_least(latest: Option<String>, installed: &Option<String>) -> Option<String> {
    match (latest, installed) {
        (Some(l), Some(i)) if newer(i, &l) => Some(i.clone()),
        (latest, _) => latest,
    }
}

pub struct CaskApp {
    pub token: String,
    pub installed: bool,
    pub artifacts: String,
}

pub type CaskApps = HashMap<String, Vec<CaskApp>>;

pub fn cask_apps(info: &Value) -> CaskApps {
    let mut map: CaskApps = HashMap::new();
    for cask in info["casks"].as_array().into_iter().flatten() {
        let Some(token) = cask["token"].as_str() else {
            continue;
        };
        for artifact in cask["artifacts"].as_array().into_iter().flatten() {
            for app in artifact["app"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                map.entry(app.to_string()).or_default().push(CaskApp {
                    token: token.to_string(),
                    installed: !cask["installed"].is_null(),
                    artifacts: cask["artifacts"].to_string(),
                });
            }
        }
    }
    map
}

pub const BUNDLE_SUFFIXES: [&str; 4] = [".ShipIt", ".savedState", ".plist", ".sfl"];

pub fn names_bundle(text: &str, id: &str) -> bool {
    let part = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    !id.is_empty()
        && text.match_indices(id).any(|(at, _)| {
            let after = &text[at + id.len()..];
            let ends = |rest: &str| !part(rest.chars().next()) || rest.starts_with(".*") || rest.starts_with(".plist");
            !part(text[..at].chars().next_back()) && (ends(after) || BUNDLE_SUFFIXES.iter().any(|s| after.strip_prefix(s).is_some_and(ends)))
        })
}

pub fn cask_source(apps: &[CaskApp], bundle: Option<&str>) -> Source {
    if let Some(c) = apps.iter().find(|c| c.installed) {
        return Source::Cask(c.token.clone());
    }
    bundle
        .and_then(|id| apps.iter().find(|c| names_bundle(&c.artifacts, id)))
        .map_or(Source::SelfApp, |c| Source::SiteCask(c.token.clone()))
}

pub fn self_updating_cask(info: &Value, source: &Source) -> bool {
    let Source::Cask(token) = source else {
        return false;
    };
    info["casks"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|c| c["token"] == token.as_str() && c["auto_updates"] == true)
}

pub fn own_versions(info: &Value, item: &Item) -> (Option<String>, Option<String>) {
    let installed = if item.kind == "app" {
        app_version(&item.path)
    } else {
        cli_version(&item.path)
    };
    let latest = at_least(
        brew_versions(info, &item.source)
            .1
            .map(|v| v.split(',').next().unwrap_or(&v).to_string()),
        &installed,
    );
    (installed, latest)
}

pub fn brew_versions(info: &Value, source: &Source) -> (Option<String>, Option<String>) {
    let s = |v: &Value| v.as_str().map(str::to_string);
    match source {
        Source::Formula(name) => info["formulae"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|f| f["name"] == name.as_str())
            .map(|f| {
                (
                    f["installed"]
                        .as_array()
                        .and_then(|i| i.last())
                        .and_then(|i| s(&i["version"])),
                    s(&f["versions"]["stable"]),
                )
            })
            .unwrap_or_default(),
        Source::Cask(token) => info["casks"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|c| c["token"] == token.as_str())
            .map(|c| (s(&c["installed"]), s(&c["version"])))
            .unwrap_or_default(),
        _ => (None, None),
    }
}

pub fn npm_command(prefix: &Path) -> Spec {
    let bin = prefix.join("bin");
    let mut command = Spec::new(bin.join("npm"));
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut dirs = vec![bin];
    dirs.extend(std::env::split_paths(&path));
    if let Ok(joined) = std::env::join_paths(dirs) {
        command.env("PATH", joined);
    }
    command
}

pub fn npm_latest(prefix: &Path, package: &str) -> Option<String> {
    let mut command = npm_command(prefix);
    command.args(["view", package, "version"]);
    let (ok, text) = run_capped(&mut command, QUERY_LIMIT).ok()?;
    let line = text.lines().last()?.trim().to_string();
    (ok && !line.is_empty() && line.len() <= 64).then_some(line)
}

pub fn npm_installed(prefix: &Path, package: &str) -> Option<String> {
    let manifest = prefix
        .join("lib/node_modules")
        .join(package)
        .join("package.json");
    let value: Value = serde_json::from_str(&fs::read_to_string(manifest).ok()?).ok()?;
    value["version"].as_str().map(str::to_string)
}

pub fn app_version(app: &Path) -> Option<String> {
    plist_value(app, "CFBundleShortVersionString")
}

pub fn bundle_id(app: &Path) -> Option<String> {
    plist_value(app, "CFBundleIdentifier")
}

pub fn plist_value(app: &Path, key: &str) -> Option<String> {
    let plist = app.join("Contents/Info.plist");
    let mut command = Spec::new("plutil");
    command.args(["-extract", key, "raw", "-o", "-"]);
    command.arg(plist);
    let (ok, text) = run_capped(&mut command, Duration::from_secs(5)).ok()?;
    let line = text.trim().to_string();
    (ok && !line.is_empty()).then_some(line)
}

pub fn update_command(item: &Item) -> Option<(Spec, String)> {
    match &item.source {
        Source::Formula(name) => {
            let mut c = Spec::new(find_bin("brew")?);
            c.args(["upgrade", name]);
            Some((c, format!("brew upgrade {name}")))
        }
        Source::Cask(token) => {
            let mut c = Spec::new(find_bin("brew")?);
            c.args(["upgrade", "--cask", "--greedy", token]);
            Some((c, format!("brew upgrade --cask --greedy {token}")))
        }
        Source::SiteCask(token) => {
            let mut c = Spec::new(find_bin("brew")?);
            c.args(["install", "--cask", "--force", token]);
            Some((c, format!("brew install --cask --force {token}")))
        }
        Source::Npm(prefix, package) => {
            let mut c = npm_command(prefix);
            c.args(["install", "-g", &format!("{package}@latest")]);
            Some((c, format!("npm install -g {package}@latest")))
        }
        Source::ClaudeNative => {
            let mut c = Spec::new(find_bin("claude")?);
            c.arg("update");
            Some((c, "claude update".to_string()))
        }
        Source::CursorNative => {
            let mut c = Spec::new(&item.path);
            c.arg("update");
            Some((c, "cursor-agent update".to_string()))
        }
        Source::SelfCli(arg) => {
            let mut c = Spec::new(&item.path);
            c.arg(arg);
            let bin = item.path.file_name()?.to_string_lossy().into_owned();
            Some((c, format!("{bin} {arg}")))
        }
        Source::MuseLauncher => {
            let mut c = Spec::new(&item.path);
            c.envs(MUSE_UPDATE_ENV).arg("--version");
            let env: Vec<String> = MUSE_UPDATE_ENV
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect();
            Some((c, format!("{} muse --version", env.join(" "))))
        }
        _ => None,
    }
}

pub fn source_name(source: &Source) -> &'static str {
    match source {
        Source::Formula(_) => "Homebrew",
        Source::Cask(_) => "Homebrew cask",
        Source::Npm(..) => "npm",
        Source::ClaudeNative => "Claude installer",
        Source::MuseLauncher => "Muse launcher",
        Source::CursorNative => "Cursor installer",
        Source::SelfCli(_) => "its own updater",
        Source::System => "macOS",
        Source::SelfApp => "the app",
        Source::SiteCask(_) => "Homebrew cask",
        Source::Unknown => "unknown",
    }
}

pub fn note(source: &Source) -> Option<&'static str> {
    match source {
        Source::System => Some("The system updates this."),
        Source::SelfApp => Some("The app updates itself."),
        Source::SiteCask(_) => Some(
            "Update installs the Homebrew cask over the app from the maker's site. Later updates also run through Homebrew.",
        ),
        Source::Unknown => {
            Some("whystack cannot tell how this was installed, so it does not update it.")
        }
        _ => None,
    }
}

pub fn newer(latest: &str, installed: &str) -> bool {
    let parts = |v: &str| -> Vec<u64> {
        v.split(['.', '_', '-', '+'])
            .map_while(|p| p.strip_prefix('R').unwrap_or(p).parse().ok())
            .collect()
    };
    parts(latest) > parts(installed)
}

pub fn updates_json() -> Result<String, String> {
    within(CHECK_LIMIT, check_json)
}

pub fn within<F>(limit: Duration, work: F) -> Result<String, String>
where
    F: FnOnce() -> Result<String, String> + Send + 'static,
{
    let (send, take) = mpsc::channel();
    thread::spawn(move || {
        let _ = send.send(work());
    });
    match take.recv_timeout(limit) {
        Ok(result) => result,
        Err(RecvTimeoutError::Timeout) => Err(format!(
            "the server stopped the check after {} seconds, because Homebrew, npm, or a provider did not answer",
            limit.as_secs()
        )),
        Err(RecvTimeoutError::Disconnected) => {
            Err("the server check stopped with an internal error".to_string())
        }
    }
}
