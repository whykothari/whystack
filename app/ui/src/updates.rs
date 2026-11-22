//! Updates for the agent CLIs and desktop apps of each provider. Other programs are not on this page.
//! The page finds how each one was installed from its real path, and updates it only through that
//! installer. The page never takes a command from the browser: it builds each command here.

use crate::providers::{
    PROVIDERS, app_path, find_bin, install_command, run_capped, run_capped_all, search_path,
};
use crate::setup::{home, short};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

const QUERY_LIMIT: Duration = Duration::from_secs(20);
/// A package manager can download a lot, so an update gets more time.
const UPDATE_LIMIT: Duration = Duration::from_secs(20 * 60);
/// The page shows the end of the output, where installers print the error.
const TAIL_CHARS: usize = 2000;

/// How a program came to this computer, from its real path.
#[derive(Clone, Debug, PartialEq)]
enum Source {
    Formula(String),
    Cask(String),
    /// The npm prefix and the package name.
    Npm(PathBuf, String),
    /// The Claude Code native installer, which has its own `claude update`.
    ClaudeNative,
    /// The Muse Code launcher script, which updates its own install.
    MuseLauncher,
    System,
    /// An app with no Homebrew cask: it updates itself.
    SelfApp,
    Unknown,
}

/// The maker's changelog of each CLI, by provider id, and of each app, by its file name.
/// The page only links to them. It does not read them.
const CHANGELOGS: [(&str, &str); 13] = [
    (
        "claude",
        "https://github.com/anthropics/claude-code/blob/main/CHANGELOG.md",
    ),
    ("codex", "https://developers.openai.com/codex/changelog"),
    ("Codex.app", "https://developers.openai.com/codex/changelog"),
    (
        "ChatGPT.app",
        "https://help.openai.com/en/articles/9703738-chatgpt-macos-app-release-notes",
    ),
    ("antigravity", "https://antigravity.google/docs/changelog"),
    (
        "Antigravity.app",
        "https://antigravity.google/docs/changelog",
    ),
    ("cursor", "https://cursor.com/changelog"),
    ("Cursor.app", "https://cursor.com/changelog"),
    ("vscode", "https://code.visualstudio.com/updates"),
    (
        "Visual Studio Code.app",
        "https://code.visualstudio.com/updates",
    ),
    ("copilot", "https://github.com/github/copilot-cli/releases"),
    ("opencode", "https://opencode.ai/changelog"),
    ("muse", "https://dev.meta.ai/docs/muse-code/changelog"),
];

fn changelog(item: &Item) -> Option<&'static str> {
    let key = if item.kind == "app" {
        item.path.file_name()?.to_string_lossy().into_owned()
    } else {
        item.id.clone()
    };
    CHANGELOGS
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, url)| *url)
}

struct Item {
    id: String,
    name: String,
    kind: &'static str,
    path: PathBuf,
    source: Source,
}

fn source_of(real: &Path, home: &Path) -> Source {
    let text = real.to_string_lossy();
    let after = |marker: &str| {
        text.split_once(marker)
            .map(|(before, rest)| (before.to_string(), rest.to_string()))
    };
    if let Some((_, rest)) = after("/Cellar/") {
        return Source::Formula(rest.split('/').next().unwrap_or("").to_string());
    }
    if let Some((_, rest)) = after("/Caskroom/") {
        return Source::Cask(rest.split('/').next().unwrap_or("").to_string());
    }
    if let Some((prefix, rest)) = after("/lib/node_modules/") {
        let mut parts = rest.split('/');
        let first = parts.next().unwrap_or("");
        let name = if first.starts_with('@') {
            format!("{first}/{}", parts.next().unwrap_or(""))
        } else {
            first.to_string()
        };
        return Source::Npm(PathBuf::from(prefix), name);
    }
    if real.starts_with(home.join(".local/share/claude")) {
        return Source::ClaudeNative;
    }
    if real.starts_with("/usr/bin") || real.starts_with("/System") || real.starts_with("/bin") {
        return Source::System;
    }
    Source::Unknown
}

/// The Muse launcher is a small script with its own update channel. A standalone binary is not.
fn muse_launcher(real: &Path) -> bool {
    let small = fs::metadata(real).is_ok_and(|m| m.len() <= 128 * 1024);
    small
        && fs::read(real).is_ok_and(|bytes| {
            let text = String::from_utf8_lossy(&bytes);
            text.contains("muse-code/launcher-") && text.contains("MUSE_SYNC_UPDATE")
        })
}

/// The launcher does a full update in the foreground when these are set. It has no `update` command.
const MUSE_UPDATE_ENV: [(&str, &str); 3] = [
    ("MUSE_NO_AUTO_UPDATE", "0"),
    ("MUSE_SYNC_UPDATE", "1"),
    ("MUSE_UPDATE_INTERVAL_SECONDS", "0"),
];
const MUSE_CHANNEL: &str = "https://api.meta.ai/muse-code/channels/muse-stable";

/// A Muse version looks like 1.4.24-R3. The text before it can be the program name.
fn muse_version(text: &str) -> Option<String> {
    text.split_whitespace()
        .map(|w| w.trim_start_matches('v'))
        .find(|w| {
            w.split_once("-R").is_some_and(|(v, r)| {
                v.split('.').count() == 3
                    && v.split('.').all(|n| n.parse::<u64>().is_ok())
                    && r.split('.').all(|n| n.parse::<u64>().is_ok())
            })
        })
        .map(str::to_string)
}

fn muse_installed(path: &Path) -> Option<String> {
    // The read must not start a background update.
    let mut c = Command::new(path);
    c.arg("--version").env("MUSE_NO_AUTO_UPDATE", "1");
    let (ok, text) = run_capped(&mut c, QUERY_LIMIT).ok()?;
    if ok { muse_version(&text) } else { None }
}

fn muse_latest() -> Option<String> {
    let mut c = Command::new("curl");
    c.args([
        "-fsSL",
        "--proto",
        "=https",
        "--max-time",
        "10",
        "--max-filesize",
        "65536",
        MUSE_CHANNEL,
    ]);
    let (ok, body) = run_capped(&mut c, QUERY_LIMIT).ok()?;
    let manifest: Value = serde_json::from_str(&body).ok().filter(|_| ok)?;
    muse_version(manifest["version"].as_str()?)
}

/// The CLIs and apps of each provider. Each real path counts once.
fn items(home: &Path, casks: &HashMap<String, String>) -> Vec<Item> {
    let mut list: Vec<Item> = Vec::new();
    let mut add = |id: String, name: String, kind: &'static str, path: PathBuf| {
        let real = fs::canonicalize(&path).unwrap_or(path);
        if list.iter().any(|i| i.path == real) {
            return;
        }
        let source = if kind == "app" {
            let file = real
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            casks
                .get(&file)
                .map(|token| Source::Cask(token.clone()))
                .unwrap_or(Source::SelfApp)
        } else if id == "muse" && muse_launcher(&real) {
            Source::MuseLauncher
        } else {
            source_of(&real, home)
        };
        list.push(Item {
            id,
            name,
            kind,
            path: real,
            source,
        });
    };
    for p in &PROVIDERS {
        if let Some(bin) = p.bins.iter().find_map(|b| find_bin(b)) {
            add(p.id.to_string(), p.name.to_string(), "cli", bin);
        }
        if let Some(app) = app_path(p.apps) {
            let name = app
                .file_stem()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            add(format!("{}-app", p.id), name, "app", app);
        }
    }
    list
}

/// One Homebrew call gives the installed and newest version of the formulas and casks of the
/// installed agents, from the local index. It does not update the index, so it stays fast.
/// AGENTS.md lets the page read Homebrew only for installed agents, so it names each package
/// and never reads the whole list of what Homebrew installed.
fn brew_info(home: &Path) -> Option<Value> {
    let brew = find_bin("brew")?;
    // bin/brew sits in the Homebrew prefix, next to Caskroom.
    let caskroom = brew.parent()?.parent()?.join("Caskroom");
    let mut names: Vec<String> = Vec::new();
    for item in items(home, &HashMap::new()) {
        let name = match &item.source {
            Source::Formula(n) | Source::Cask(n) => n.clone(),
            // A cask app is a copy in /Applications. Its cask is the app name in lower case, with - for each space.
            _ if item.kind == "app" => {
                let token = item
                    .path
                    .file_stem()
                    .map(|n| n.to_string_lossy().to_lowercase().replace(' ', "-"))
                    .unwrap_or_default();
                if token.is_empty() || !caskroom.join(&token).is_dir() {
                    continue;
                }
                token
            }
            _ => continue,
        };
        if !name.is_empty() && !names.contains(&name) {
            names.push(name);
        }
    }
    if names.is_empty() {
        return None;
    }
    let mut command = Command::new(brew);
    command
        .args(["info", "--json=v2"])
        .args(&names)
        .env("HOMEBREW_NO_AUTO_UPDATE", "1");
    let (ok, text) = run_capped(&mut command, QUERY_LIMIT).ok()?;
    ok.then(|| serde_json::from_str(&text).ok()).flatten()
}

/// The app file of each installed cask, such as "Ghostty.app" to "ghostty".
fn cask_apps(info: &Value) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for cask in info["casks"].as_array().into_iter().flatten() {
        let Some(token) = cask["token"].as_str() else {
            continue;
        };
        for artifact in cask["artifacts"].as_array().into_iter().flatten() {
            for app in artifact["app"].as_array().into_iter().flatten() {
                if let Some(app) = app.as_str() {
                    map.insert(app.to_string(), token.to_string());
                }
            }
        }
    }
    map
}

/// Homebrew does not track the version of a cask that updates itself, so its record goes stale.
fn self_updating_cask(info: &Value, source: &Source) -> bool {
    let Source::Cask(token) = source else {
        return false;
    };
    info["casks"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|c| c["token"] == token.as_str() && c["auto_updates"] == true)
}

/// The installed and newest version that Homebrew knows.
fn brew_versions(info: &Value, source: &Source) -> (Option<String>, Option<String>) {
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

/// npm from the same Node install, with its bin folder first on PATH, as npm is a Node script.
fn npm_command(prefix: &Path) -> Command {
    let bin = prefix.join("bin");
    let mut command = Command::new(bin.join("npm"));
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut dirs = vec![bin];
    dirs.extend(std::env::split_paths(&path));
    if let Ok(joined) = std::env::join_paths(dirs) {
        command.env("PATH", joined);
    }
    command
}

fn npm_latest(prefix: &Path, package: &str) -> Option<String> {
    let mut command = npm_command(prefix);
    command.args(["view", package, "version"]);
    let (ok, text) = run_capped(&mut command, QUERY_LIMIT).ok()?;
    let line = text.lines().last()?.trim().to_string();
    (ok && !line.is_empty() && line.len() <= 64).then_some(line)
}

fn npm_installed(prefix: &Path, package: &str) -> Option<String> {
    let manifest = prefix
        .join("lib/node_modules")
        .join(package)
        .join("package.json");
    let value: Value = serde_json::from_str(&fs::read_to_string(manifest).ok()?).ok()?;
    value["version"].as_str().map(str::to_string)
}

fn app_version(app: &Path) -> Option<String> {
    let plist = app.join("Contents/Info.plist");
    let mut command = Command::new("plutil");
    command.args(["-extract", "CFBundleShortVersionString", "raw", "-o", "-"]);
    command.arg(plist);
    let (ok, text) = run_capped(&mut command, Duration::from_secs(5)).ok()?;
    let line = text.trim().to_string();
    (ok && !line.is_empty()).then_some(line)
}

/// The program and arguments that update an item, and the same as text for the page.
fn update_command(item: &Item) -> Option<(Command, String)> {
    match &item.source {
        Source::Formula(name) => {
            let mut c = Command::new(find_bin("brew")?);
            c.args(["upgrade", name]);
            Some((c, format!("brew upgrade {name}")))
        }
        Source::Cask(token) => {
            let mut c = Command::new(find_bin("brew")?);
            c.args(["upgrade", "--cask", token]);
            Some((c, format!("brew upgrade --cask {token}")))
        }
        Source::Npm(prefix, package) => {
            let mut c = npm_command(prefix);
            c.args(["install", "-g", &format!("{package}@latest")]);
            Some((c, format!("npm install -g {package}@latest")))
        }
        Source::ClaudeNative => {
            let mut c = Command::new(find_bin("claude")?);
            c.arg("update");
            Some((c, "claude update".to_string()))
        }
        Source::MuseLauncher => {
            let mut c = Command::new(&item.path);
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

fn source_name(source: &Source) -> &'static str {
    match source {
        Source::Formula(_) => "Homebrew",
        Source::Cask(_) => "Homebrew cask",
        Source::Npm(..) => "npm",
        Source::ClaudeNative => "Claude installer",
        Source::MuseLauncher => "Muse launcher",
        Source::System => "macOS",
        Source::SelfApp => "the app",
        Source::Unknown => "unknown",
    }
}

fn note(source: &Source) -> Option<&'static str> {
    match source {
        Source::System => Some("The system updates this."),
        Source::SelfApp => Some("The app updates itself."),
        Source::Unknown => {
            Some("whystack cannot tell how this was installed, so it does not update it.")
        }
        _ => None,
    }
}

/// Splits a version into numbers, so 2.10 is newer than 2.9. Text after a number, such as "_1" or
/// Muse's "-R3", is a revision.
fn newer(latest: &str, installed: &str) -> bool {
    let parts = |v: &str| -> Vec<u64> {
        v.split(['.', '_', '-', '+'])
            .map_while(|p| p.strip_prefix('R').unwrap_or(p).parse().ok())
            .collect()
    };
    parts(latest) > parts(installed)
}

pub fn updates_json() -> Result<String, String> {
    let home = home().ok_or("cannot find your home folder")?;
    let info = brew_info(&home).unwrap_or(Value::Null);
    let list = items(&home, &cask_apps(&info));
    // The npm and version calls each wait on the network or a process, so they run at the same time.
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
                    if self_updating_cask(info, &item.source) {
                        return json!({
                            "id": item.id,
                            "name": item.name,
                            "kind": item.kind,
                            "path": short(&item.path),
                            "source": source_name(&item.source),
                            "outdated": false,
                            "changelog": changelog(item),
                            "note": "It updates itself, so Homebrew does not know its version.",
                        });
                    }
                    let (installed, latest) = match &item.source {
                        Source::Formula(_) | Source::Cask(_) => brew_versions(info, &item.source),
                        Source::Npm(prefix, package) => {
                            (npm_installed(prefix, package), npm_latest(prefix, package))
                        }
                        // The native installer keeps each version in a folder named for it.
                        Source::ClaudeNative => (
                            item.path
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned()),
                            claude_npm
                                .as_ref()
                                .and_then(|p| npm_latest(p, "@anthropic-ai/claude-code")),
                        ),
                        Source::MuseLauncher => (muse_installed(&item.path), muse_latest()),
                        Source::SelfApp => (app_version(&item.path), None),
                        _ => (None, None),
                    };
                    let outdated =
                        matches!((&latest, &installed), (Some(l), Some(i)) if newer(l, i));
                    json!({
                        "id": item.id,
                        "name": item.name,
                        "kind": item.kind,
                        "path": short(&item.path),
                        "source": source_name(&item.source),
                        "installed": installed,
                        "latest": latest,
                        "outdated": outdated,
                        "command": update_command(item).map(|(_, text)| text),
                        "changelog": changelog(item),
                        "note": note(&item.source),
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
        // The version of this whystack-ui build. The page does not look up a newer release.
        "whystack": env!("CARGO_PKG_VERSION"),
    })
    .to_string())
}

struct Job {
    id: String,
    state: &'static str,
    output: String,
}

static JOBS: Mutex<Vec<Job>> = Mutex::new(Vec::new());

fn jobs() -> Vec<Value> {
    JOBS.lock()
        .unwrap_or_else(|p| p.into_inner())
        .iter()
        .map(|j| json!({ "id": j.id, "state": j.state, "output": j.output }))
        .collect()
}

pub fn jobs_json() -> Result<String, String> {
    Ok(json!({ "jobs": jobs() }).to_string())
}

fn set_job(id: &str, state: &'static str, output: String) {
    let mut list = JOBS.lock().unwrap_or_else(|p| p.into_inner());
    list.retain(|j| j.id != id);
    list.push(Job {
        id: id.to_string(),
        state,
        output,
    });
}

fn tail(text: &str) -> String {
    let count = text.chars().count();
    text.chars()
        .skip(count.saturating_sub(TAIL_CHARS))
        .collect()
}

/// Starts the update of one item in the background. The page asks for its state later.
pub fn run_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let id = value["id"].as_str().ok_or("id is missing")?.to_string();
    let home = home().ok_or("cannot find your home folder")?;
    let info = brew_info(&home).unwrap_or(Value::Null);
    let item = items(&home, &cask_apps(&info))
        .into_iter()
        .find(|i| i.id == id)
        .ok_or_else(|| format!("no provider CLI or app named {id}"))?;
    if self_updating_cask(&info, &item.source) {
        return Err(format!("{} updates itself", item.name));
    }
    let (mut command, _) =
        update_command(&item).ok_or_else(|| format!("whystack cannot update {}", item.name))?;
    {
        let list = JOBS.lock().unwrap_or_else(|p| p.into_inner());
        if list.iter().any(|j| j.id == id && j.state == "running") {
            return Err(format!("{} is updating already", item.name));
        }
    }
    set_job(&id, "running", String::new());
    thread::spawn(move || {
        let (state, output) = match run_capped_all(&mut command, UPDATE_LIMIT) {
            Ok((true, text)) => ("done", tail(&text)),
            Ok((false, text)) => ("failed", tail(&text)),
            Err(e) => ("failed", e),
        };
        set_job(&id, state, output);
    });
    Ok(json!({ "ok": true }).to_string())
}

/// Installs a provider CLI that is not on this computer, with the command from the maker's docs.
/// The page sends only the provider id. The job id is install:<id>, next to the update jobs.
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
    {
        let list = JOBS.lock().unwrap_or_else(|p| p.into_inner());
        if list.iter().any(|j| j.id == job && j.state == "running") {
            return Err(format!("{name} is installing already"));
        }
    }
    let mut command = Command::new("/bin/bash");
    // pipefail: a failed download in `curl ... | bash` fails the job.
    command
        .args(["-o", "pipefail", "-c", line])
        .env("PATH", search_path());
    set_job(&job, "running", String::new());
    thread::spawn(move || {
        let (state, output) = match run_capped_all(&mut command, UPDATE_LIMIT) {
            Ok((true, text)) => ("done", tail(&text)),
            Ok((false, text)) => ("failed", tail(&text)),
            Err(e) => ("failed", e),
        };
        set_job(&job, state, output);
    });
    Ok(json!({ "ok": true }).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn reads_muse_versions() {
        assert_eq!(muse_version("muse 1.4.24-R3"), Some("1.4.24-R3".into()));
        assert_eq!(muse_version("1.4.24-R3.1"), Some("1.4.24-R3.1".into()));
        assert_eq!(muse_version("muse 1.4.24"), None);
    }
}
