//! Updates for the agent CLIs and desktop apps of each provider. Other programs are not on this page.
//! The page finds how each one was installed from its real path, and updates it only through that
//! installer. The page never takes a command from the browser: it builds each command here.

use crate::providers::{
    PROVIDERS, app_path, find_bin, install_command, run_capped, run_capped_all, save_with,
    search_path,
};
use crate::setup::{home, short};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, MutexGuard, Once};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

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
    /// The Cursor CLI installer, which has its own `cursor-agent update`.
    CursorNative,
    /// A CLI from an install script that has its own update command, such as `agy update`.
    SelfCli(&'static str),
    System,
    /// An app with no Homebrew cask: it updates itself.
    SelfApp,
    /// An app from the maker's site that has a Homebrew cask. Update installs the cask over it.
    SiteCask(String),
    Unknown,
}

/// The maker's changelog of each CLI, by provider id, and of each app, by its file name.
/// The page only links to them. It does not read them.
const CHANGELOGS: [(&str, &str); 16] = [
    (
        "claude",
        "https://github.com/anthropics/claude-code/blob/main/CHANGELOG.md",
    ),
    (
        "codex",
        "https://learn.chatgpt.com/docs/changelog?type=codex-cli",
    ),
    (
        "Codex.app",
        "https://learn.chatgpt.com/docs/changelog?type=codex-app",
    ),
    (
        "ChatGPT.app",
        "https://learn.chatgpt.com/docs/changelog?type=codex-app",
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
    (
        "Claude.app",
        "https://support.claude.com/en/articles/12138966-release-notes",
    ),
    ("grok", "https://x.ai/changelog/build"),
    ("Grok Bot.app", "https://x.ai/changelog/bot"),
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

/// The version that a CLI prints, such as "1.0.3" from "GitHub Copilot CLI 1.0.3".
fn cli_version(bin: &Path) -> Option<String> {
    version_word(&crate::providers::version(bin)?)
}

fn version_word(line: &str) -> Option<String> {
    line.split_whitespace()
        .map(|w| {
            w.trim_start_matches('v')
                .trim_end_matches(|c: char| !c.is_ascii_alphanumeric())
        })
        .find(|w| w.starts_with(|c: char| c.is_ascii_digit()) && w.contains('.'))
        .map(str::to_string)
}

/// The download page of an app whose provider page is about its CLI.
const APP_SITE: [(&str, &str); 2] = [
    ("claude", "https://claude.com/download"),
    ("cursor", "https://cursor.com/download"),
];

/// The maker's page of the provider, for an item that you update by hand. The page only links to it.
fn site(item: &Item) -> Option<&'static str> {
    // An app id is the provider id, then "-app", and then a number for a second app.
    let id = item.id.split("-app").next().unwrap_or(&item.id);
    // An app has its own download page when the provider page is about its CLI.
    if item.kind == "app"
        && let Some((_, page)) = APP_SITE.iter().find(|(p, _)| *p == id)
    {
        return Some(page);
    }
    PROVIDERS
        .iter()
        .find(|p| p.id == id)
        .map(|p| p.site)
        .filter(|s| !s.is_empty())
}

struct Item {
    id: String,
    name: String,
    kind: &'static str,
    path: PathBuf,
    source: Source,
    /// The app ships a CLI inside its bundle, so its row stands for both.
    with_cli: bool,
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
    if real.starts_with(home.join(".local/share/cursor-agent")) {
        return Source::CursorNative;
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
/// The update command of each CLI that its maker's install script puts on PATH, by provider id.
/// Each one was read from the CLI's own help.
const SELF_UPDATE: [(&str, &str); 3] = [
    ("antigravity", "update"),
    ("grok", "update"),
    ("opencode", "upgrade"),
];

/// The Homebrew cask of each CLI from its maker's installer, by provider id.
/// Homebrew does not install these CLIs, but its cask gives their newest version.
const CLI_CASKS: [(&str, &str); 2] = [("antigravity", "antigravity-cli"), ("cursor", "cursor-cli")];

fn cli_cask(item: &Item) -> Option<&'static str> {
    if !matches!(item.source, Source::CursorNative | Source::SelfCli(_)) {
        return None;
    }
    CLI_CASKS
        .iter()
        .find(|(id, _)| *id == item.id)
        .map(|(_, cask)| *cask)
}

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
    let body = crate::web::get_text(MUSE_CHANNEL, 65_536, Duration::from_secs(10)).ok()?;
    let manifest: Value = serde_json::from_str(&body).ok()?;
    muse_version(manifest["version"].as_str()?)
}

/// The CLIs and apps of each provider. Each real path counts once.
fn items(home: &Path, casks: &HashMap<String, (String, bool)>) -> Vec<Item> {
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
                .map(|(token, installed)| {
                    if *installed {
                        Source::Cask(token.clone())
                    } else {
                        Source::SiteCask(token.clone())
                    }
                })
                .unwrap_or(Source::SelfApp)
        } else if id == "muse" && muse_launcher(&real) {
            Source::MuseLauncher
        } else {
            match source_of(&real, home) {
                // A CLI from the maker's install script can still update itself.
                Source::Unknown => SELF_UPDATE
                    .iter()
                    .find(|(p, _)| *p == id)
                    .map_or(Source::Unknown, |(_, arg)| Source::SelfCli(arg)),
                source => source,
            }
        };
        list.push(Item {
            id,
            name,
            kind,
            path: real,
            source,
            with_cli: false,
        });
    };
    for p in &PROVIDERS {
        if let Some(bin) = p.bins.iter().find_map(|b| find_bin(b)) {
            add(p.id.to_string(), p.name.to_string(), "cli", bin);
        }
        // A provider can have more than one app, such as Codex and ChatGPT. Each installed app is a row.
        let apps = p.apps.iter().filter_map(|a| app_path(&[a]));
        for (n, app) in apps.enumerate() {
            let name = app
                .file_stem()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let id = if n == 0 {
                format!("{}-app", p.id)
            } else {
                format!("{}-app-{}", p.id, n + 1)
            };
            add(id, name, "app", app);
        }
    }
    fold_bundled(&mut list);
    list
}

/// A CLI that ships inside an app bundle, such as `code` in Visual Studio Code.app, has the
/// installer and updater of that app. Its row would only repeat the app row, so the app row
/// stands for both.
fn fold_bundled(list: &mut Vec<Item>) {
    let inside = |cli: &Item, app: &Item| cli.kind != "app" && cli.path.starts_with(&app.path);
    let folded: Vec<PathBuf> = list
        .iter()
        .filter(|app| app.kind == "app" && list.iter().any(|cli| inside(cli, app)))
        .map(|app| app.path.clone())
        .collect();
    list.retain(|i| i.kind == "app" || !folded.iter().any(|app| i.path.starts_with(app)));
    for app in list.iter_mut().filter(|i| folded.contains(&i.path)) {
        app.with_cli = true;
    }
}

/// One Homebrew call gives the installed and newest version of the formulas and casks of the
/// installed agents, from the local index. It does not update the index, so it stays fast.
/// AGENTS.md lets the page read Homebrew only for installed agents, so it names each package
/// and never reads the whole list of what Homebrew installed.
fn brew_info(home: &Path) -> Option<Value> {
    let brew = find_bin("brew")?;
    // bin/brew sits in the Homebrew prefix, next to Caskroom.
    let caskroom = brew.parent()?.parent()?.join("Caskroom");
    refresh_brew_index(&brew, home);
    // A name that Homebrew does not know makes the whole call fail, so a guessed name must be in its list of casks.
    let known = fs::read_to_string(brew_api(home).join("cask_names.txt")).unwrap_or_default();
    let known: Vec<&str> = known.lines().collect();
    let mut names: Vec<String> = Vec::new();
    for item in items(home, &HashMap::new()) {
        let name = match &item.source {
            Source::Formula(n) | Source::Cask(n) => n.clone(),
            // A CLI from its maker's installer has no update check, but Homebrew knows the newest version of its cask.
            _ if cli_cask(&item).is_some_and(|c| known.contains(&c)) => {
                cli_cask(&item).unwrap_or_default().to_string()
            }
            // A cask app is a copy in /Applications. Its cask is the app name in lower case, with - for each space.
            // An app from the maker's site has the same cask, which gives its newest version.
            _ if item.kind == "app" => {
                let token = item
                    .path
                    .file_stem()
                    .map(|n| n.to_string_lossy().to_lowercase().replace(' ', "-"))
                    .unwrap_or_default();
                if token.is_empty()
                    || !(caskroom.join(&token).is_dir() || known.contains(&token.as_str()))
                {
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

/// The folder of the Homebrew index, which brew keeps in its cache.
fn brew_api(home: &Path) -> PathBuf {
    home.join("Library/Caches/Homebrew/api")
}

/// How old the Homebrew index can be before a check reads a new one.
const INDEX_AGE: Duration = Duration::from_secs(6 * 60 * 60);
/// When this app last asked brew for a new index, so a failed update does not run on each check.
static INDEX_TRIED: Mutex<Option<Instant>> = Mutex::new(None);

/// The newest versions come from the Homebrew index. brew info never updates it, so an old index
/// says that an outdated app is current. A check reads a new index when it is more than 6 hours old.
fn refresh_brew_index(brew: &Path, home: &Path) {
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
    let mut command = Command::new(brew);
    command
        .args(["update", "--quiet"])
        .env("HOMEBREW_NO_ANALYTICS", "1")
        .env("HOMEBREW_NO_INSTALL_CLEANUP", "1");
    // A slow or failed update leaves the old index, and the check goes on with it.
    let _ = run_capped(&mut command, Duration::from_secs(60));
}

/// The newest version of the cask whose app or binary is this file, from the Homebrew index.
/// A cask version can end in ",<build>", which is not part of the version that the app shows.
fn cask_latest(info: &Value, item: &Item) -> Option<String> {
    let file = item.path.file_name()?.to_string_lossy().into_owned();
    let token = cli_cask(item);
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

/// A version that is newer than the one in the index is the newest one that whystack knows.
fn at_least(latest: Option<String>, installed: &Option<String>) -> Option<String> {
    match (latest, installed) {
        (Some(l), Some(i)) if newer(i, &l) => Some(i.clone()),
        (latest, _) => latest,
    }
}

/// The app file of each installed cask, such as "Ghostty.app" to "ghostty".
/// A cask that is not installed only gives a newest version. It does not make Homebrew the installer.
/// The second value says whether Homebrew installed the cask.
fn cask_apps(info: &Value) -> HashMap<String, (String, bool)> {
    let mut map = HashMap::new();
    for cask in info["casks"].as_array().into_iter().flatten() {
        let Some(token) = cask["token"].as_str() else {
            continue;
        };
        let installed = !cask["installed"].is_null();
        for artifact in cask["artifacts"].as_array().into_iter().flatten() {
            for app in artifact["app"].as_array().into_iter().flatten() {
                if let Some(app) = app.as_str() {
                    map.insert(app.to_string(), (token.to_string(), installed));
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

/// The versions of a cask that updates itself. Homebrew does not know the installed version, but the
/// app bundle or the CLI does. The index still knows the newest version of the cask, so the two compare.
fn own_versions(info: &Value, item: &Item) -> (Option<String>, Option<String>) {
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
            // --greedy also updates a cask that updates itself, which brew upgrade skips by default.
            c.args(["upgrade", "--cask", "--greedy", token]);
            Some((c, format!("brew upgrade --cask --greedy {token}")))
        }
        Source::SiteCask(token) => {
            let mut c = Command::new(find_bin("brew")?);
            c.args(["install", "--cask", "--force", token]);
            Some((c, format!("brew install --cask --force {token}")))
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
        Source::CursorNative => {
            let mut c = Command::new(&item.path);
            c.arg("update");
            Some((c, "cursor-agent update".to_string()))
        }
        Source::SelfCli(arg) => {
            let mut c = Command::new(&item.path);
            c.arg(arg);
            let bin = item.path.file_name()?.to_string_lossy().into_owned();
            Some((c, format!("{bin} {arg}")))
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
        Source::CursorNative => "Cursor installer",
        Source::SelfCli(_) => "its own updater",
        Source::System => "macOS",
        Source::SelfApp => "the app",
        Source::SiteCask(_) => "Homebrew cask",
        Source::Unknown => "unknown",
    }
}

fn note(source: &Source) -> Option<&'static str> {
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
                        let (installed, latest) = own_versions(info, item);
                        let outdated =
                            matches!((&latest, &installed), (Some(l), Some(i)) if newer(l, i));
                        return json!({
                            "id": item.id,
                            "name": item.name,
                            "kind": item.kind,
                            "withCli": item.with_cli,
                            "path": short(&item.path),
                            "source": source_name(&item.source),
                            "installed": installed,
                            "latest": latest,
                            "outdated": outdated,
                            "changelog": changelog(item),
                            "site": site(item),
                            "command": update_command(item).map(|(_, text)| text),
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
                        Source::SelfApp | Source::SiteCask(_) => {
                            let installed = app_version(&item.path);
                            (
                                installed.clone(),
                                at_least(cask_latest(info, item), &installed),
                            )
                        }
                        Source::CursorNative | Source::SelfCli(_) => {
                            let installed = cli_version(&item.path);
                            (
                                installed.clone(),
                                at_least(cask_latest(info, item), &installed),
                            )
                        }
                        // With no known installer, the CLI still says its own version.
                        _ => (cli_version(&item.path), None),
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

/// One update or install. Jobs in one lane run one at a time, in the order you asked for them.
/// Jobs in different lanes run at the same time.
struct Job {
    id: String,
    name: String,
    lane: String,
    state: &'static str,
    output: String,
    /// When the job started to run, in milliseconds since 1970, or 0 while it waits.
    started: u64,
}

/// The work of a queued job: it runs the installer and gives the state and the output.
type Task = Box<dyn FnOnce() -> (&'static str, String) + Send>;

static JOBS: Mutex<Vec<Job>> = Mutex::new(Vec::new());
/// The work of each queued job, by job id. Only this process can run it, so a restart drops it.
static TASKS: Mutex<Vec<(String, Task)>> = Mutex::new(Vec::new());
static LOADED: Once = Once::new();

/// The output of a job that was running when whystack-ui stopped. Its installer may have stopped too.
const CUT_SHORT: &str = "whystack-ui stopped during this update, so the result is unknown. The installer may still be running. Wait a few minutes, then check again.";
/// A queued job never installs after a restart, so a restart does not change the computer by itself.
/// It fails with this reason, so the page shows why and offers Retry.
const NOT_STARTED: &str = "whystack-ui closed before this update started. Start the update again.";
const CANCELLED: &str = "You cancelled the update before it started.";

/// The lane of an update, from its installer.
fn lane(source: &Source, id: &str) -> String {
    match source {
        // Homebrew stops at once when another brew process holds its update lock or the lock of a cask.
        Source::Formula(_) | Source::Cask(_) | Source::SiteCask(_) => "brew".to_string(),
        // Two npm -g installs into one prefix can break the files of each other.
        Source::Npm(prefix, _) => format!("npm:{}", prefix.display()),
        // Each other updater changes only its own files.
        _ => id.to_string(),
    }
}

/// The lane of an install, from the command in the maker's docs.
fn install_lane(line: &str, job: &str) -> String {
    if line.starts_with("brew ") {
        return "brew".to_string();
    }
    if line.starts_with("npm ") {
        return npm_lane(npm_prefix());
    }
    job.to_string()
}

/// The global prefix of the npm on PATH, as npm itself gives it. A shim, such as the one of asdf, sits
/// outside that prefix, so the folder above its bin folder is not the prefix.
fn npm_prefix() -> Option<PathBuf> {
    let mut command = Command::new(find_bin("npm")?);
    command.args(["prefix", "-g"]).env("PATH", search_path());
    let text = run_capped(&mut command, QUERY_LIMIT).ok().filter(|(ok, _)| *ok)?.1;
    Some(PathBuf::from(text.trim()))
}

/// The npm lane of a prefix. An update reads its prefix from a real path, so the prefix is made real too,
/// and an install and an update into one prefix share one lane.
fn npm_lane(prefix: Option<PathBuf>) -> String {
    prefix
        .filter(|p| !p.as_os_str().is_empty())
        .map(|p| fs::canonicalize(&p).unwrap_or(p))
        .map_or_else(|| "npm".to_string(), |p| format!("npm:{}", p.display()))
}

/// The results of updates and installs, in update-jobs-<port> in the state folder, so a restart keeps them.
#[cfg(not(test))]
fn jobs_file() -> Option<PathBuf> {
    crate::mac::state_dir()
        .ok()
        .map(|d| d.join(format!("update-jobs-{}.json", crate::port())))
}

/// Tests never read or write the jobs file of this computer.
#[cfg(test)]
fn jobs_file() -> Option<PathBuf> {
    None
}

/// The jobs of the last start. A job that was running or waiting then has no result.
fn read_jobs(text: &str) -> Vec<Job> {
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
                // A failed state shows the reason and a Retry button on the page.
                "queued" => ("failed", NOT_STARTED.to_string()),
                _ => ("failed", CUT_SHORT.to_string()),
            };
            Some(Job {
                id: j["id"].as_str()?.to_string(),
                name: j["name"].as_str().unwrap_or("").to_string(),
                lane: j["lane"].as_str().unwrap_or("").to_string(),
                state,
                output,
                started: j["started"].as_u64().unwrap_or(0),
            })
        })
        .collect()
}

/// The job list, with the saved jobs read in once.
fn job_list() -> MutexGuard<'static, Vec<Job>> {
    LOADED.call_once(|| {
        // Only a plain file: a pipe in its place would stop each request here.
        let saved = jobs_file()
            .filter(|f| fs::symlink_metadata(f).is_ok_and(|m| m.is_file()))
            .and_then(|f| fs::read_to_string(f).ok())
            .map(|t| read_jobs(&t))
            .unwrap_or_default();
        JOBS.lock().unwrap_or_else(|p| p.into_inner()).extend(saved);
    });
    JOBS.lock().unwrap_or_else(|p| p.into_inner())
}

fn tasks() -> MutexGuard<'static, Vec<(String, Task)>> {
    TASKS.lock().unwrap_or_else(|p| p.into_inner())
}

fn jobs_value(list: &[Job]) -> Vec<Value> {
    list.iter()
        .map(|j| {
            json!({ "id": j.id, "name": j.name, "lane": j.lane, "state": j.state, "output": j.output, "started": j.started })
        })
        .collect()
}

fn jobs() -> Vec<Value> {
    jobs_value(&job_list())
}

pub fn jobs_json() -> Result<String, String> {
    Ok(json!({ "jobs": jobs() }).to_string())
}

/// Saves the list. The output can name folders of this computer, so only you can read the file.
fn save(list: &[Job]) {
    if let Some(file) = jobs_file() {
        let text = json!({ "jobs": jobs_value(list) }).to_string();
        if let Err(e) = save_with(&file, &text, Some(0o600)) {
            eprintln!("whystack-ui: {e}");
        }
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis().try_into().unwrap_or(u64::MAX))
}

/// Puts a job at the end of its lane, or gives `busy` when it waits or runs already. One lock holds
/// the check and the add, so two requests at the same time cannot both add it.
fn enqueue(id: &str, name: &str, lane: String, task: Task, busy: String) -> Result<(), String> {
    {
        let mut list = job_list();
        if list
            .iter()
            .any(|j| j.id == id && matches!(j.state, "queued" | "running"))
        {
            return Err(busy);
        }
        list.retain(|j| j.id != id);
        list.push(Job {
            id: id.to_string(),
            name: name.to_string(),
            lane: lane.clone(),
            state: "queued",
            output: String::new(),
            started: 0,
        });
        tasks().push((id.to_string(), task));
        save(&list);
    }
    next(&lane);
    Ok(())
}

/// Starts the first queued job of a lane when no job of that lane runs.
fn next(lane: &str) {
    let mut list = job_list();
    if list.iter().any(|j| j.lane == lane && j.state == "running") {
        return;
    }
    let Some(job) = list
        .iter_mut()
        .find(|j| j.lane == lane && j.state == "queued")
    else {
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
        // A panic fails only this job, so the lane goes on to the next one.
        let (state, output) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(task))
            .unwrap_or_else(|_| ("failed", "The update stopped with an error.".to_string()));
        finish(&id, state, output);
        next(&lane);
    });
}

fn finish(id: &str, state: &'static str, output: String) {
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

/// Shown under a Homebrew lock error. The page shows the last error line, so this line comes last.
const BREW_LOCKED: &str = "Error: Another Homebrew process is blocking this update. It may be an update whystack-ui started before restarting. Wait for it to finish, then click Retry.";

/// Homebrew stops at once when another brew process holds its update lock or the lock of a package.
/// The lock goes away when that process ends, so a Retry then works.
fn brew_locked(output: &str) -> bool {
    [
        "`brew update` process is already running",
        "process has already locked",
        "Homebrew update process is already in progress",
    ]
    .iter()
    .any(|m| output.contains(m))
}

/// Takes a queued job out of its lane. A running installer is not stopped, as an install that
/// stops halfway can break the program.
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

fn tail(text: &str) -> String {
    let count = text.chars().count();
    text.chars()
        .skip(count.saturating_sub(TAIL_CHARS))
        .collect()
}

/// Puts the update of one item in its lane. The page asks for its state later.
pub fn run_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let id = value["id"].as_str().ok_or("id is missing")?.to_string();
    let home = home().ok_or("cannot find your home folder")?;
    let info = brew_info(&home).unwrap_or(Value::Null);
    let item = items(&home, &cask_apps(&info))
        .into_iter()
        .find(|i| i.id == id)
        .ok_or_else(|| format!("no provider CLI or app named {id}"))?;
    // A cask that updates itself, such as ChatGPT, still updates here, with the --greedy command that the
    // list offers. Homebrew compares its own record, not the app, so the app version is read before and after.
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
    let task: Task = Box::new(move || {
        let (mut state, mut output) = match run_capped_all(&mut command, UPDATE_LIMIT) {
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
    let mut command = Command::new("/bin/bash");
    // pipefail: a failed download in `curl ... | bash` fails the job.
    command
        .args(["-o", "pipefail", "-c", line])
        .env("PATH", search_path());
    let task: Task = Box::new(move || match run_capped_all(&mut command, UPDATE_LIMIT) {
        Ok((true, text)) => ("done", tail(&text)),
        Ok((false, text)) => ("failed", tail(&text)),
        Err(e) => ("failed", e),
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

#[cfg(test)]
mod tests {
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

    // A restart keeps each result. A job that was running then fails with a reason, not "no record".
    // A job that waited fails with a reason, so a restart never starts an install by itself.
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

    // Homebrew items share one lane, npm items share a lane per prefix, and each other updater has its own.
    // A Homebrew lock error gets one more line that says to wait and click Retry. Other errors do not.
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
        // An install into a prefix whose path holds a symlink shares the lane of an update into the real prefix.
        let real = std::env::temp_dir().join("whystack-lane-real");
        let link = std::env::temp_dir().join("whystack-lane-link");
        fs::create_dir_all(&real).unwrap();
        let _ = fs::remove_file(&link);
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert_eq!(
            npm_lane(Some(link.clone())),
            lane(&Source::Npm(fs::canonicalize(&real).unwrap(), "pkg".into()), "codex")
        );
        assert_eq!(npm_lane(None), "npm");
        assert_eq!(
            install_lane("curl -fsSL https://x | bash", "install:x"),
            "install:x"
        );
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

    // One lane runs one job at a time, in order. Other lanes run at the same time. A failed job does
    // not stop its lane, and a cancelled job never runs.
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
        // The same item twice is refused while it waits.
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
        // The part after the comma is a build id, so the version drops it.
        let agy = item("antigravity", "cli", "/x/agy", Source::SelfCli("update"));
        assert_eq!(cask_latest(&info, &agy), Some("1.5.14".into()));
        // An app matches its cask by its app file, not by its name.
        let app = item(
            "codex-app",
            "app",
            "/Applications/ChatGPT.app",
            Source::SiteCask("chatgpt".into()),
        );
        assert_eq!(cask_latest(&info, &app), Some("26.2".into()));
        // A CLI with no cask in the list, or of another source, gets no version.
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
}
