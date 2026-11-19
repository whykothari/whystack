//! The agent providers on this computer: each CLI, desktop app, and config folder that the page can find.

use crate::setup::{home, short};
use serde_json::{Value, json};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

pub struct Provider {
    pub id: &'static str,
    /// The company that makes it. The page shows one card per company.
    company: &'static str,
    pub name: &'static str,
    /// The CLI names, first match wins. An editor app can also hold its CLI in the bundle.
    bins: &'static [&'static str],
    apps: &'static [&'static str],
    /// The config folder in your home folder. Empty when the provider has none that the page knows.
    config: &'static str,
    /// The page signs in to MCP servers only through CLIs with a checked `mcp login`, `logout`, and `list`.
    pub mcp: bool,
}

pub const PROVIDERS: [Provider; 9] = [
    Provider {
        id: "claude",
        company: "Anthropic",
        name: "Claude Code",
        bins: &["claude"],
        apps: &["Claude.app"],
        config: ".claude",
        mcp: true,
    },
    Provider {
        id: "codex",
        company: "OpenAI",
        name: "Codex",
        bins: &["codex"],
        apps: &["Codex.app", "ChatGPT.app"],
        config: ".codex",
        mcp: true,
    },
    Provider {
        id: "antigravity",
        company: "Google",
        name: "Antigravity",
        bins: &["agy", "antigravity"],
        apps: &["Antigravity.app"],
        config: ".gemini/antigravity",
        mcp: false,
    },
    Provider {
        id: "grok",
        company: "xAI",
        name: "Grok Build",
        bins: &["grok"],
        apps: &[],
        config: ".grok",
        mcp: false,
    },
    Provider {
        id: "grok-bot",
        company: "Anysphere",
        name: "Grok Bot",
        bins: &[],
        apps: &["Grok Bot.app"],
        config: "",
        mcp: false,
    },
    Provider {
        id: "cursor",
        company: "Anysphere",
        name: "Cursor",
        bins: &["cursor-agent", "cursor"],
        apps: &["Cursor.app"],
        config: ".cursor",
        mcp: false,
    },
    Provider {
        id: "vscode",
        company: "Microsoft",
        name: "VS Code",
        bins: &["code"],
        apps: &["Visual Studio Code.app"],
        config: ".vscode",
        mcp: false,
    },
    Provider {
        id: "copilot",
        company: "Microsoft",
        name: "GitHub Copilot CLI",
        bins: &["copilot"],
        apps: &[],
        config: ".copilot",
        mcp: false,
    },
    Provider {
        id: "opencode",
        company: "OpenCode",
        name: "OpenCode",
        bins: &["opencode"],
        apps: &[],
        config: ".config/opencode",
        mcp: false,
    },
];

/// An app started from the Dock gets a short PATH, so the usual install folders are searched too.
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

pub fn find_bin(name: &str) -> Option<PathBuf> {
    search_dirs()
        .into_iter()
        .map(|dir| dir.join(name))
        .find(|path| path.is_file())
}

/// Runs a command for at most `limit`, and kills it after that. Gives success and stdout.
pub fn run_capped(command: &mut Command, limit: Duration) -> Result<(bool, String), String> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot start the command: {e}"))?;
    let mut out = child.stdout.take().expect("stdout is piped");
    // A reader thread keeps the pipe empty, so a long output cannot stop the child.
    let reader = thread::spawn(move || {
        let mut text = String::new();
        let _ = out.read_to_string(&mut text);
        text
    });
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break Some(status);
        }
        if start.elapsed() > limit {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        thread::sleep(Duration::from_millis(100));
    };
    let text = reader.join().unwrap_or_default();
    match status {
        Some(status) => Ok((status.success(), text)),
        None => Err(format!("the command took more than {} s", limit.as_secs())),
    }
}

fn version(bin: &Path) -> Option<String> {
    let (ok, text) = run_capped(Command::new(bin).arg("--version"), Duration::from_secs(5)).ok()?;
    let line = text
        .lines()
        .find(|l| !l.trim().is_empty())?
        .trim()
        .to_string();
    (ok && line.len() <= 80).then_some(line)
}

/// Asks the CLI whether you are signed in. Only Claude and Codex have a status command that the page checked.
/// The detail keeps only the sign-in method, because a status line can end with part of an API key.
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
            match status["loggedIn"].as_bool() {
                Some(true) => json!({ "state": "signed_in", "detail": status["authMethod"] }),
                Some(false) => json!({ "state": "signed_out" }),
                None => unknown,
            }
        }
        "codex" => match run_capped(Command::new(bin).args(["login", "status"]), limit) {
            Ok((true, text)) => {
                // Some Codex versions print the method on stderr, which the page does not read.
                let method = text
                    .lines()
                    .find_map(|l| l.strip_prefix("Logged in using "))
                    .and_then(|rest| rest.split(" - ").next());
                json!({ "state": "signed_in", "detail": method })
            }
            Ok((false, _)) => json!({ "state": "signed_out" }),
            Err(_) => unknown,
        },
        _ => unknown,
    }
}

fn app_path(names: &[&str]) -> Option<PathBuf> {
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
        "usage": crate::usage::has_logs(provider.id),
    })
}

pub fn providers_json() -> Result<String, String> {
    let home = home().ok_or("cannot find your home folder")?;
    // Each --version call can take a second, so all providers run at the same time.
    let rows: Vec<Value> = thread::scope(|scope| {
        let handles: Vec<_> = PROVIDERS
            .iter()
            .map(|p| {
                let home = &home;
                scope.spawn(move || detect(p, home))
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or(Value::Null))
            .collect()
    });
    // One entry per company, in the order of the list, with each product of that company.
    let mut companies: Vec<(String, Vec<Value>)> = Vec::new();
    for row in rows {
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
    Ok(json!({ "companies": companies }).to_string())
}
