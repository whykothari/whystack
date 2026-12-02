use super::*;

fn job(id: &str, state: &'static str, output: &str) -> Job {
    Job {
        id: id.into(),
        name: id.to_uppercase(),
        lane: "brew".into(),
        state,
        output: output.into(),
        started: 0,
    }
}

#[test]
fn saved_jobs_survive_a_restart() {
    let list = vec![
        job("a", "done", "ok"),
        job("b", "failed", "Error: no space"),
        job("c", "running", ""),
        job("d", "queued", ""),
        job("e", "cancelled", CANCELLED),
    ];
    let text = json!({ "jobs": jobs_value(&list) }).to_string();
    let back = read_jobs(&text);
    let seen: Vec<(&str, &str, &str, &str)> = back
        .iter()
        .map(|j| (j.id.as_str(), j.name.as_str(), j.state, j.output.as_str()))
        .collect();
    assert_eq!(
        seen,
        vec![
            ("a", "A", "done", "ok"),
            ("b", "B", "failed", "Error: no space"),
            ("c", "C", "failed", CUT_SHORT),
            ("d", "D", "failed", NOT_STARTED),
            ("e", "E", "cancelled", CANCELLED),
        ]
    );
    assert!(back.iter().all(|j| j.lane == "brew"));
    assert!(read_jobs("not json").is_empty());
}

#[test]
fn names_a_held_homebrew_lock() {
    assert!(brew_locked(
        "Error: Another `brew update` process is already running.\nPlease wait"
    ));
    assert!(brew_locked(
        "Error: A `brew upgrade claude` process has already locked /opt/homebrew/Caskroom/claude."
    ));
    assert!(!brew_locked("Error: Download failed"));
}

#[test]
fn picks_a_lane_per_installer() {
    assert_eq!(lane(&Source::Cask("claude".into()), "claude-app"), "brew");
    assert_eq!(lane(&Source::Formula("gh".into()), "gh"), "brew");
    assert_eq!(
        lane(&Source::SiteCask("cursor".into()), "cursor-app"),
        "brew"
    );
    let npm = |prefix: &str| Source::Npm(PathBuf::from(prefix), "pkg".into());
    assert_eq!(
        lane(&npm("/opt/homebrew"), "codex"),
        lane(&npm("/opt/homebrew"), "copilot")
    );
    assert_ne!(
        lane(&npm("/opt/homebrew"), "codex"),
        lane(&npm("/usr/local"), "codex")
    );
    assert_eq!(
        lane(&Source::SelfCli("update"), "antigravity"),
        "antigravity"
    );
    assert_eq!(lane(&Source::ClaudeNative, "claude"), "claude");
    assert_eq!(install_lane("brew install --cask x", "install:x"), "brew");
    let real = std::env::temp_dir().join("whystack-lane-real");
    let link = std::env::temp_dir().join("whystack-lane-link");
    fs::create_dir_all(&real).unwrap();
    let _ = fs::remove_file(&link);
    std::os::unix::fs::symlink(&real, &link).unwrap();
    assert_eq!(
        npm_lane(Some(link.clone())),
        lane(
            &Source::Npm(fs::canonicalize(&real).unwrap(), "pkg".into()),
            "codex"
        )
    );
    assert_eq!(npm_lane(None), "npm");
    assert_eq!(
        install_lane("curl -fsSL https://x | bash", "install:x"),
        "install:x"
    );
}

fn slow(script: &'static str) -> impl FnOnce() -> Result<String, String> + Send + 'static {
    move || {
        let mut command = Spec::new("/bin/sh");
        command.args(["-c", script]);
        run_capped(&mut command, Duration::from_secs(30)).map(|(_, text)| text)
    }
}

#[test]
fn replies_at_the_limit_when_a_command_hangs() {
    let start = Instant::now();
    let reply = within(Duration::from_secs(1), slow("sleep 20"));
    assert!(start.elapsed() < Duration::from_secs(5));
    assert!(
        reply
            .unwrap_err()
            .contains("stopped the check after 1 seconds")
    );
}

#[test]
fn replies_at_the_limit_when_a_child_is_killed() {
    let start = Instant::now();
    let reply = within(Duration::from_secs(1), slow("sleep 20 & kill -9 $$"));
    assert!(start.elapsed() < Duration::from_secs(5));
    assert!(
        reply
            .unwrap_err()
            .contains("stopped the check after 1 seconds")
    );
}

#[test]
fn replies_when_the_check_panics() {
    let reply = within(Duration::from_secs(5), || panic!("a test panic"));
    assert!(reply.unwrap_err().contains("internal error"));
}

#[test]
fn gives_the_check_result_in_time() {
    let reply = within(Duration::from_secs(5), slow("echo fine"));
    assert_eq!(reply.unwrap().trim(), "fine");
}

fn state_of(id: &str) -> &'static str {
    job_list()
        .iter()
        .find(|j| j.id == id)
        .map_or("none", |j| j.state)
}

fn wait_for(id: &str, state: &str) {
    let end = Instant::now() + Duration::from_secs(5);
    while state_of(id) != state {
        assert!(
            Instant::now() < end,
            "{id} is {} and not {state}",
            state_of(id)
        );
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn lanes_queue_and_run_in_parallel() {
    let (release, hold) = std::sync::mpsc::channel::<()>();
    let ran = std::sync::Arc::new(Mutex::new(Vec::new()));
    let task = |id: &'static str, state: &'static str| -> Task {
        let ran = ran.clone();
        Box::new(move || {
            ran.lock().unwrap().push(id);
            (state, String::new())
        })
    };
    let first: Task = Box::new(move || {
        hold.recv().ok();
        ("failed", "Error: lock".into())
    });
    enqueue("q1", "Q1", "test-a".into(), first, "busy".into()).unwrap();
    enqueue(
        "q2",
        "Q2",
        "test-a".into(),
        task("q2", "done"),
        "busy".into(),
    )
    .unwrap();
    enqueue(
        "q3",
        "Q3",
        "test-a".into(),
        task("q3", "done"),
        "busy".into(),
    )
    .unwrap();
    enqueue(
        "q4",
        "Q4",
        "test-b".into(),
        task("q4", "done"),
        "busy".into(),
    )
    .unwrap();
    assert_eq!(
        enqueue(
            "q2",
            "Q2",
            "test-a".into(),
            task("q2", "done"),
            "busy".into()
        ),
        Err("busy".into())
    );
    wait_for("q4", "done");
    assert_eq!((state_of("q1"), state_of("q2")), ("running", "queued"));
    assert!(cancel_json(r#"{"id":"q1"}"#).is_err());
    cancel_json(r#"{"id":"q3"}"#).unwrap();
    release.send(()).unwrap();
    wait_for("q2", "done");
    assert_eq!(state_of("q1"), "failed");
    assert_eq!(state_of("q3"), "cancelled");
    assert_eq!(*ran.lock().unwrap(), vec!["q4", "q2"]);
}

#[test]
fn cli_version_line() {
    let pick = version_word;
    assert_eq!(pick("GitHub Copilot CLI 1.0.3."), Some("1.0.3".into()));
    assert_eq!(pick("v2.1.0"), Some("2.1.0".into()));
    assert_eq!(pick("no version"), None);
}

#[test]
fn finds_the_installer() {
    let home = Path::new("/Users/me");
    let src = |p: &str| source_of(Path::new(p), home);
    assert_eq!(
        src("/opt/homebrew/Cellar/git/2.56.0_1/bin/git"),
        Source::Formula("git".into())
    );
    assert_eq!(
        src("/opt/homebrew/Caskroom/copilot-cli/1.0/copilot"),
        Source::Cask("copilot-cli".into())
    );
    assert_eq!(
        src("/Users/me/.nvm/versions/node/v24/lib/node_modules/@openai/codex/bin/codex.js"),
        Source::Npm(
            PathBuf::from("/Users/me/.nvm/versions/node/v24"),
            "@openai/codex".into()
        )
    );
    assert_eq!(
        src("/Users/me/.local/share/claude/versions/2.1.0"),
        Source::ClaudeNative
    );
    assert_eq!(
        src("/Users/me/.local/share/cursor-agent/versions/2026.11.19-f005e9d/cursor-agent"),
        Source::CursorNative
    );
    assert_eq!(src("/usr/bin/jq"), Source::System);
    assert_eq!(src("/Users/me/.local/bin/agy"), Source::Unknown);
}

#[test]
fn compares_versions() {
    assert!(newer("2.10.0", "2.9.9"));
    assert!(newer("2.56.1", "2.56.0_1"));
    assert!(!newer("1.0.0", "1.0.0"));
    assert!(!newer("0.9", "1.0"));
    assert!(newer("1.4.24-R3", "1.4.24-R2"));
}

fn item(id: &str, kind: &'static str, path: &str, source: Source) -> Item {
    Item {
        id: id.into(),
        name: id.into(),
        kind,
        path: PathBuf::from(path),
        source,
        with_cli: false,
    }
}

#[test]
fn folds_a_cli_inside_an_app_into_the_app() {
    let mut list = vec![
        item(
            "vscode",
            "cli",
            "/Applications/Visual Studio Code.app/Contents/Resources/app/bin/code",
            Source::Unknown,
        ),
        item(
            "vscode-app",
            "app",
            "/Applications/Visual Studio Code.app",
            Source::Cask("visual-studio-code".into()),
        ),
        item("codex", "cli", "/opt/homebrew/bin/codex", Source::Unknown),
        item(
            "other",
            "cli",
            "/Applications/Visual Studio Code Insiders.app/bin/code",
            Source::Unknown,
        ),
    ];
    fold_bundled(&mut list);
    let ids: Vec<&str> = list.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(ids, ["vscode-app", "codex", "other"]);
    assert!(list[0].with_cli);
    assert!(!list[1].with_cli);
}

#[test]
fn finds_the_newest_cask_version() {
    let info = json!({ "casks": [
        { "token": "cursor-cli", "version": "2026.11.22-e9042b2" },
        { "token": "antigravity-cli", "version": "1.5.14,5302690847260672" },
        { "token": "chatgpt", "version": "26.2", "artifacts": [{ "app": ["ChatGPT.app"] }] },
    ]});
    let cursor = item("cursor", "cli", "/x/cursor-agent", Source::CursorNative);
    assert_eq!(
        cask_latest(&info, &cursor),
        Some("2026.11.22-e9042b2".into())
    );
    let agy = item("antigravity", "cli", "/x/agy", Source::SelfCli("update"));
    assert_eq!(cask_latest(&info, &agy), Some("1.5.14".into()));
    let app = item(
        "codex-app",
        "app",
        "/Applications/ChatGPT.app",
        Source::SiteCask("chatgpt".into()),
    );
    assert_eq!(cask_latest(&info, &app), Some("26.2".into()));
    let grok = item("grok", "cli", "/x/grok", Source::SelfCli("update"));
    assert_eq!(cask_latest(&info, &grok), None);
    let npm = item("cursor", "cli", "/x/cursor-agent", Source::Unknown);
    assert_eq!(cask_latest(&info, &npm), None);
}

#[test]
fn keeps_a_newer_installed_version() {
    let have = Some("2.0".to_string());
    assert_eq!(at_least(Some("1.9".into()), &have), Some("2.0".into()));
    assert_eq!(at_least(Some("2.1".into()), &have), Some("2.1".into()));
    assert_eq!(at_least(None, &have), None);
}

#[test]
fn reads_muse_versions() {
    assert_eq!(muse_version("muse 1.4.24-R3"), Some("1.4.24-R3".into()));
    assert_eq!(muse_version("1.4.24-R3.1"), Some("1.4.24-R3.1".into()));
    assert_eq!(muse_version("muse 1.4.24"), None);
}

#[test]
fn install_lines_need_no_shell() {
    assert_eq!(
        install_parts("npm install -g @openai/codex"),
        Ok(InstallParts::Npm("@openai/codex".into()))
    );
    assert_eq!(
        install_parts("curl -fsSL https://claude.ai/install.sh | bash"),
        Ok(InstallParts::Script("https://claude.ai/install.sh".into()))
    );
    assert_eq!(
        install_parts("curl https://cursor.com/install -fsS | bash"),
        Ok(InstallParts::Script("https://cursor.com/install".into()))
    );
    assert!(install_parts("rm -rf / ; echo").is_err());
}
