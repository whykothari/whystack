use crate::mac::state_dir;
use crate::setup::{home, short};
use serde_json::{Value, json};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub struct Provider {
    pub id: &'static str,
    pub company: &'static str,
    pub name: &'static str,
    pub bins: &'static [&'static str],
    pub apps: &'static [&'static str],
    config: &'static str,
    pub mcp: bool,
    pub acp: &'static str,
    install: &'static str,
    pub site: &'static str,
}

pub const PROVIDERS: [Provider; 10] = [
    Provider {
        id: "claude",
        company: "Anthropic",
        name: "Claude Code",
        bins: &["claude"],
        apps: &["Claude.app"],
        config: ".claude",
        mcp: true,
        acp: "claude-acp",
        install: "curl -fsSL https://claude.ai/install.sh | bash",
        site: "https://claude.com/product/claude-code",
    },
    Provider {
        id: "codex",
        company: "OpenAI",
        name: "Codex",
        bins: &["codex"],
        apps: &["Codex.app", "ChatGPT.app"],
        config: ".codex",
        mcp: true,
        acp: "codex-acp",
        install: "npm install -g @openai/codex",
        site: "https://developers.openai.com/codex",
    },
    Provider {
        id: "antigravity",
        company: "Google",
        name: "Antigravity",
        bins: &["agy", "antigravity"],
        apps: &["Antigravity.app"],
        config: ".gemini/antigravity",
        mcp: false,
        acp: "antigravity-acp",
        install: "",
        site: "https://antigravity.google",
    },
    Provider {
        id: "grok",
        company: "xAI",
        name: "Grok Build",
        bins: &["grok"],
        apps: &[],
        config: ".grok",
        mcp: false,
        acp: "grok-build",
        install: "npm install -g @xai-official/grok",
        site: "https://x.ai/cli",
    },
    Provider {
        id: "grok-bot",
        company: "xAI",
        name: "Grok Bot",
        bins: &[],
        apps: &["Grok Bot.app"],
        config: "",
        mcp: false,
        acp: "",
        install: "",
        site: "https://x.ai/bot",
    },
    Provider {
        id: "cursor",
        company: "xAI",
        name: "Cursor",
        bins: &["cursor-agent", "cursor"],
        apps: &["Cursor.app"],
        config: ".cursor",
        mcp: false,
        acp: "cursor",
        install: "curl https://cursor.com/install -fsS | bash",
        site: "https://cursor.com/cli",
    },
    Provider {
        id: "vscode",
        company: "Microsoft",
        name: "VS Code",
        bins: &["code"],
        apps: &["Visual Studio Code.app"],
        config: ".vscode",
        mcp: false,
        acp: "",
        install: "",
        site: "https://code.visualstudio.com",
    },
    Provider {
        id: "copilot",
        company: "Microsoft",
        name: "GitHub Copilot CLI",
        bins: &["copilot"],
        apps: &[],
        config: ".copilot",
        mcp: false,
        acp: "github-copilot-cli",
        install: "npm install -g @github/copilot",
        site: "https://github.com/features/copilot/cli",
    },
    Provider {
        id: "opencode",
        company: "OpenCode",
        name: "OpenCode",
        bins: &["opencode"],
        apps: &[],
        config: ".config/opencode",
        mcp: false,
        acp: "opencode",
        install: "curl -fsSL https://opencode.ai/install | bash",
        site: "https://opencode.ai",
    },
    Provider {
        id: "muse",
        company: "Meta",
        name: "Muse Code",
        bins: &["muse"],
        apps: &[],
        config: "",
        mcp: false,
        acp: "muse-code",
        install: "",
        site: "https://dev.meta.ai/docs/muse-code",
    },
];

fn search_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    if let Some(h) = home() {
        dirs.push(h.join(".local/bin"));
        dirs.push(h.join(".grok/bin"));
    }
    dirs.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    dirs
}

pub fn search_path() -> std::ffi::OsString {
    std::env::join_paths(search_dirs()).unwrap_or_default()
}

pub fn find_bin(name: &str) -> Option<PathBuf> {
    search_dirs()
        .into_iter()
        .map(|dir| dir.join(name))
        .find(|path| path.is_file())
}

pub fn run_capped(command: &mut Command, limit: Duration) -> Result<(bool, String), String> {
    run_limited(command, limit, false)
}

pub fn run_capped_all(command: &mut Command, limit: Duration) -> Result<(bool, String), String> {
    run_limited(command, limit, true)
}

const PIPE_GRACE: Duration = Duration::from_secs(2);

fn run_limited(
    command: &mut Command,
    limit: Duration,
    stderr: bool,
) -> Result<(bool, String), String> {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(if stderr {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .spawn()
        .map_err(|e| format!("cannot start the command: {e}"))?;
    let group = child.id();
    let read = |pipe: Option<Box<dyn Read + Send>>| {
        let (send, take) = mpsc::channel();
        thread::spawn(move || {
            let mut text = String::new();
            if let Some(mut pipe) = pipe {
                let _ = pipe.read_to_string(&mut text);
            }
            let _ = send.send(text);
        });
        take
    };
    let out = read(
        child
            .stdout
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
    );
    let err = read(
        child
            .stderr
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
    );
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break Some(status);
        }
        if start.elapsed() > limit {
            let _ = child.kill();
            let _ = child.wait();
            crate::keychain::kill_group(group);
            break None;
        }
        thread::sleep(Duration::from_millis(100));
    };
    let end = Instant::now().max(start + limit) + PIPE_GRACE;
    let collect = |take: mpsc::Receiver<String>| {
        take.recv_timeout(end.saturating_duration_since(Instant::now()))
            .map_err(|_| crate::keychain::kill_group(group))
            .unwrap_or_default()
    };
    let mut text = collect(out);
    let err = collect(err);
    if !err.is_empty() {
        text.push('\n');
        text.push_str(&err);
    }
    match status {
        Some(status) => Ok((status.success(), text)),
        None => Err(format!(
            "the command took more than {} seconds",
            limit.as_secs()
        )),
    }
}

pub fn version(bin: &Path) -> Option<String> {
    let (ok, text) = run_capped(Command::new(bin).arg("--version"), Duration::from_secs(5)).ok()?;
    let line = text
        .lines()
        .find(|l| !l.trim().is_empty())?
        .trim()
        .to_string();
    (ok && line.len() <= 80).then_some(line)
}

fn auth(id: &str, bin: &Path) -> Value {
    let unknown = json!({ "state": "unknown" });
    let limit = Duration::from_secs(10);
    match id {
        "claude" => {
            let Ok((_, text)) =
                run_capped(Command::new(bin).args(["auth", "status", "--json"]), limit)
            else {
                return unknown;
            };
            let Ok(status) = serde_json::from_str::<Value>(&text) else {
                return unknown;
            };
            signed(status["loggedIn"].as_bool(), status["authMethod"].clone())
        }
        "codex" => match run_capped_all(Command::new(bin).args(["login", "status"]), limit) {
            Ok((true, text)) => {
                let method = text
                    .lines()
                    .find_map(|l| l.strip_prefix("Logged in using "))
                    .and_then(|rest| rest.split(" - ").next());
                json!({ "state": "signed_in", "detail": method })
            }
            Ok((false, _)) => json!({ "state": "signed_out" }),
            Err(_) => unknown,
        },
        "grok" => {
            let mut state = grok_state(bin, limit);
            if state == Some(false) {
                state = grok_state(bin, limit).or(state);
            }
            signed(state, json!("Grok account"))
        }
        _ => unknown,
    }
}

fn signed(state: Option<bool>, detail: Value) -> Value {
    match state {
        Some(true) => json!({ "state": "signed_in", "detail": detail }),
        Some(false) => json!({ "state": "signed_out" }),
        None => json!({ "state": "unknown" }),
    }
}

fn grok_state(bin: &Path, limit: Duration) -> Option<bool> {
    match run_capped_all(Command::new(bin).arg("models"), limit) {
        Ok((true, text)) => grok_signed_in(&text),
        _ => None,
    }
}

fn grok_signed_in(text: &str) -> Option<bool> {
    let text = text.to_lowercase();
    if text.contains("you are logged in") {
        Some(true)
    } else if text.contains("not authenticated") || text.contains("not logged in") {
        Some(false)
    } else {
        None
    }
}

fn login_args(id: &str) -> Option<&'static [&'static str]> {
    match id {
        "claude" => Some(&["auth", "login"]),
        "codex" | "grok" | "muse" => Some(&["login"]),
        _ => None,
    }
}

fn logout_args(id: &str) -> Option<&'static [&'static str]> {
    match id {
        "claude" => Some(&["auth", "logout"]),
        "codex" => Some(&["logout"]),
        _ => None,
    }
}

pub fn install_command(id: &str) -> Option<(&'static str, &'static str)> {
    PROVIDERS
        .iter()
        .find(|p| p.id == id && !p.install.is_empty())
        .map(|p| (p.name, p.install))
}

pub fn checks_login(id: &str) -> bool {
    matches!(id, "claude" | "codex" | "grok")
}

fn login_command(provider: &Provider) -> Option<String> {
    let bin = provider.bins.first()?;
    login_args(provider.id).map(|args| format!("{bin} {}", args.join(" ")))
}

fn status(provider: &Provider, row: &Value) -> (&'static str, Option<String>) {
    if row["path"].is_null() && row["app"].is_null() {
        return ("missing", None);
    }
    let bin = provider.bins.first().copied().unwrap_or_default();
    if !row["path"].is_null() && row["version"].is_null() {
        return (
            "warning",
            Some(format!("{bin} --version failed, so the CLI may not work.")),
        );
    }
    let checked = checks_login(provider.id);
    match (row["auth"]["state"].as_str(), login_command(provider)) {
        (Some("signed_out"), Some(login)) => (
            "error",
            Some(format!("{} is not signed in. Run {login}.", provider.name)),
        ),
        (Some("unknown"), Some(_)) if checked => (
            "warning",
            Some("The sign-in check failed or took too long.".to_string()),
        ),
        _ => ("ready", None),
    }
}

pub fn app_path(names: &[&str]) -> Option<PathBuf> {
    let mut roots = vec![PathBuf::from("/Applications")];
    if let Some(h) = home() {
        roots.push(h.join("Applications"));
    }
    roots
        .iter()
        .flat_map(|root| names.iter().map(move |name| root.join(name)))
        .find(|path| path.is_dir())
}

fn detect(provider: &Provider, home: &Path) -> Value {
    let app = app_path(provider.apps);
    let bin = provider.bins.iter().find_map(|name| {
        find_bin(name).or_else(|| {
            let inside = app.as_ref()?.join("Contents/Resources/app/bin").join(name);
            inside.is_file().then_some(inside)
        })
    });
    let config = (!provider.config.is_empty())
        .then(|| home.join(provider.config))
        .filter(|dir| dir.is_dir());
    json!({
        "id": provider.id,
        "company": provider.company,
        "name": provider.name,
        "bin": provider.bins.first(),
        "path": bin.as_deref().map(short),
        "version": bin.as_deref().and_then(version),
        "auth": bin.as_deref().map(|b| auth(provider.id, b)),
        "app": app.as_deref().map(short),
        "config": config.as_deref().map(short),
        "mcp": provider.mcp,
        "mcpCheck": crate::mcp::check_kind(provider.id),
        "acp": (!provider.acp.is_empty()).then_some(provider.acp),
        "install": (!provider.install.is_empty()).then_some(provider.install),
        "site": (!provider.site.is_empty()).then_some(provider.site),
        "login": login_command(provider),
        "logout": logout_args(provider.id).is_some(),
        "usage": crate::usage::has_logs(provider.id),
    })
}

const LOGIN_LIMIT: Duration = Duration::from_secs(300);

struct LoginJob {
    id: &'static str,
    child: Child,
    started: Instant,
    state: &'static str,
}

static LOGINS: Mutex<Vec<LoginJob>> = Mutex::new(Vec::new());

fn login_jobs() -> Vec<Value> {
    let mut jobs = LOGINS.lock().unwrap_or_else(|p| p.into_inner());
    for job in jobs.iter_mut().filter(|j| j.state == "waiting") {
        match job.child.try_wait() {
            Ok(Some(status)) => job.state = if status.success() { "done" } else { "failed" },
            Ok(None) if job.started.elapsed() > LOGIN_LIMIT => {
                let _ = job.child.kill();
                let _ = job.child.wait();
                job.state = "timed_out";
            }
            Ok(None) => {}
            Err(_) => job.state = "failed",
        }
    }
    jobs.iter()
        .map(|j| json!({ "id": j.id, "state": j.state }))
        .collect()
}

pub fn login_jobs_json() -> Result<String, String> {
    Ok(json!({ "jobs": login_jobs() }).to_string())
}

pub fn login_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let id = value["id"].as_str().ok_or("id is missing")?;
    let provider = PROVIDERS
        .iter()
        .find(|p| p.id == id)
        .ok_or_else(|| format!("no provider named {id}"))?;
    let args = login_args(provider.id)
        .ok_or_else(|| format!("the page cannot sign in to {}", provider.name))?;
    let bin = provider
        .bins
        .iter()
        .find_map(|name| find_bin(name))
        .ok_or_else(|| format!("cannot find the {} CLI on this computer", provider.name))?;
    let mut jobs = LOGINS.lock().unwrap_or_else(|p| p.into_inner());
    if jobs
        .iter()
        .any(|j| j.id == provider.id && j.state == "waiting")
    {
        return Err(format!(
            "a sign-in to {} already waits for the browser",
            provider.name
        ));
    }
    let child = Command::new(bin)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot start the sign-in: {e}"))?;
    jobs.retain(|j| j.id != provider.id);
    jobs.push(LoginJob {
        id: provider.id,
        child,
        started: Instant::now(),
        state: "waiting",
    });
    Ok(json!({ "ok": true }).to_string())
}

pub fn logout_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let id = value["id"].as_str().ok_or("id is missing")?;
    let provider = PROVIDERS
        .iter()
        .find(|p| p.id == id)
        .ok_or_else(|| format!("no provider named {id}"))?;
    let args = logout_args(provider.id)
        .ok_or_else(|| format!("the page cannot sign out of {}", provider.name))?;
    let bin = provider
        .bins
        .iter()
        .find_map(|name| find_bin(name))
        .ok_or_else(|| format!("cannot find the {} CLI on this computer", provider.name))?;
    let (ok, _) = run_capped(Command::new(bin).args(args), Duration::from_secs(20))?;
    Ok(json!({ "ok": ok }).to_string())
}

pub fn seconds_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

fn cache_file() -> Result<PathBuf, String> {
    Ok(state_dir()?.join("providers.json"))
}

fn keep_last_good(row: &mut Value, last: Option<&Value>) {
    let Some(last) = last else { return };
    let checked = |r: &Value| {
        matches!(
            r["auth"]["state"].as_str(),
            Some("signed_in" | "signed_out")
        )
    };
    let failed =
        row["auth"]["state"] == "unknown" && checks_login(row["id"].as_str().unwrap_or(""));
    if failed && checked(last) && last["retained"] != true && row["path"] == last["path"] {
        row["auth"] = last["auth"].clone();
        row["retained"] = json!(true);
        row["status"] = json!("warning");
        row["message"] =
            json!("The last sign-in check failed. This shows the result of the check before it.");
    }
}

pub fn save(path: &Path, text: &str) -> Result<(), String> {
    save_with(path, text, None)
}

pub fn save_with(path: &Path, text: &str, mode: Option<u32>) -> Result<(), String> {
    let dir = path.parent().ok_or("the cache file has no folder")?;
    fs::create_dir_all(dir).map_err(|e| format!("cannot make {}: {e}", short(dir)))?;
    crate::atomic::write(path, text, mode).map_err(|e| format!("cannot save {}: {e}", short(path)))
}

pub fn load(path: &Path) -> Option<Value> {
    fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
}

pub fn saved() -> Option<Value> {
    let text = fs::read_to_string(cache_file().ok()?).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn providers_json(fresh: bool) -> Result<String, String> {
    let file = cache_file()?;
    let saved = load(&file);
    if !fresh && let Some(mut saved) = saved.clone() {
        crate::connected::after_read(&saved);
        crate::connected::annotate(&mut saved);
        saved["cached"] = json!(true);
        saved["jobs"] = json!(login_jobs());
        return Ok(saved.to_string());
    }
    let last: Vec<Value> = saved
        .as_ref()
        .and_then(|s| s["companies"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|c| c["products"].as_array())
        .flatten()
        .cloned()
        .collect();
    let home = home().ok_or("cannot find your home folder")?;
    let rows: Vec<Value> = thread::scope(|scope| {
        let handles: Vec<_> = PROVIDERS
            .iter()
            .map(|p| {
                let home = &home;
                scope.spawn(move || {
                    let mut row = detect(p, home);
                    let (state, message) = status(p, &row);
                    row["status"] = json!(state);
                    row["message"] = json!(message);
                    row
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or(Value::Null))
            .collect()
    });
    let mut companies: Vec<(String, Vec<Value>)> = Vec::new();
    for mut row in rows {
        let before = last.iter().find(|l| l["id"] == row["id"]);
        keep_last_good(&mut row, before);
        let name = row["company"].as_str().unwrap_or("").to_string();
        match companies.iter_mut().find(|(n, _)| *n == name) {
            Some((_, products)) => products.push(row),
            None => companies.push((name, vec![row])),
        }
    }
    let companies: Vec<Value> = companies
        .into_iter()
        .map(|(name, products)| json!({ "name": name, "products": products }))
        .collect();
    let mut result = json!({ "companies": companies, "checkedAt": seconds_now() });
    if let Err(e) = save(&file, &result.to_string()) {
        result["saveError"] = json!(e);
    }
    crate::connected::after_read(&result);
    crate::connected::annotate(&mut result);
    result["cached"] = json!(false);
    result["jobs"] = json!(login_jobs());
    Ok(result.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn returns_when_a_killed_child_leaves_its_pipe_open() {
        let start = Instant::now();
        let mut command = Command::new("/bin/sh");
        command.args(["-c", "sleep 20 & kill -9 $$"]);
        let (ok, _) = run_capped(&mut command, Duration::from_secs(1)).unwrap();
        assert!(!ok);
        assert!(start.elapsed() < Duration::from_secs(8));
    }

    #[test]
    fn stops_the_whole_group_after_the_limit() {
        let start = Instant::now();
        let mut command = Command::new("/bin/sh");
        command.args(["-c", "sleep 20 & wait"]);
        let reply = run_capped(&mut command, Duration::from_secs(1));
        assert!(reply.unwrap_err().contains("more than 1 seconds"));
        assert!(start.elapsed() < Duration::from_secs(8));
    }

    #[test]
    fn reads_grok_models() {
        assert_eq!(
            grok_signed_in("You are logged in as a@example.com\n* grok-4 (default)"),
            Some(true)
        );
        assert_eq!(
            grok_signed_in("Not logged in. Run grok login."),
            Some(false)
        );
        assert_eq!(grok_signed_in("* grok-4"), None);
    }

    #[test]
    fn says_what_to_do() {
        let codex = &PROVIDERS[1];
        let row =
            json!({ "path": "~/bin/codex", "version": "0.1", "auth": { "state": "signed_out" } });
        assert_eq!(
            status(codex, &row),
            (
                "error",
                Some("Codex is not signed in. Run codex login.".to_string())
            )
        );
        let broken = json!({ "path": "~/bin/codex", "version": null, "auth": null });
        assert_eq!(status(codex, &broken).0, "warning");
        assert_eq!(
            status(codex, &json!({ "path": null, "app": null })).0,
            "missing"
        );
    }

    #[test]
    fn keeps_one_good_result() {
        let good =
            json!({ "id": "codex", "path": "~/bin/codex", "auth": { "state": "signed_in" } });
        let mut row =
            json!({ "id": "codex", "path": "~/bin/codex", "auth": { "state": "unknown" } });
        keep_last_good(&mut row, Some(&good));
        assert_eq!(row["auth"]["state"], "signed_in");
        assert_eq!(row["retained"], true);
        let mut next =
            json!({ "id": "codex", "path": "~/bin/codex", "auth": { "state": "unknown" } });
        keep_last_good(&mut next, Some(&row));
        assert_eq!(next["auth"]["state"], "unknown");
    }
}
