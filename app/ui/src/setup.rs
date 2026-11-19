//! Where the stack repo is. Both whystack commands read its path from ~/.config/whystack/repo.
//! The whystack repo keeps its stack in stack/, next to app/. A stack repo of its own keeps it at the top.

use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::RwLock;

const REPO_URL: &str = "https://github.com/whykothari/whystack.git";
const MAX_PATH: usize = 1024;

static ROOT: RwLock<Option<PathBuf>> = RwLock::new(None);

pub fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

fn config_file() -> Option<PathBuf> {
    home().map(|h| h.join(".config/whystack/repo"))
}

/// "stack/" for the whystack repo, or "" for a stack repo of its own.
pub fn stack_prefix(repo: &Path) -> &'static str {
    if repo.join("stack/roles").is_dir() {
        "stack/"
    } else {
        ""
    }
}

fn is_repo(dir: &Path) -> bool {
    dir.join(stack_prefix(dir)).join("roles").is_dir()
}

fn expand(text: &str) -> Option<PathBuf> {
    let text = text.trim();
    if text == "~" {
        return home();
    }
    match text.strip_prefix("~/") {
        Some(rest) => home().map(|h| h.join(rest)),
        None => Some(PathBuf::from(text)),
    }
}

/// A path inside home as ~/..., so the page shows no user name.
pub fn short(path: &Path) -> String {
    match home().and_then(|h| path.strip_prefix(h).ok().map(Path::to_path_buf)) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_string(),
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}

/// The config file wins. A build from a clone falls back to that clone, as bin/whystack falls back to its own place.
/// Both use the real path, as bin/whystack does with pwd -P.
pub fn load() {
    let from_config = config_file()
        .and_then(|file| fs::read_to_string(file).ok())
        .and_then(|text| expand(&text))
        .and_then(|dir| fs::canonicalize(dir).ok())
        .filter(|dir| is_repo(dir));
    // A build from a clone runs in app/ui, two folders down from the repo.
    let own = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .and_then(|dir| fs::canonicalize(dir).ok())
        .filter(|dir| is_repo(dir));
    *ROOT.write().unwrap_or_else(|p| p.into_inner()) = from_config.or(own);
}

pub fn root() -> Result<PathBuf, String> {
    ROOT.read()
        .unwrap_or_else(|p| p.into_inner())
        .clone()
        .ok_or_else(|| "no whystack repo is set up yet".to_string())
}

/// The folder with roles/, tools/, and agents/.
pub fn stack() -> Result<PathBuf, String> {
    let repo = root()?;
    Ok(match stack_prefix(&repo) {
        "" => repo,
        prefix => repo.join(prefix.trim_end_matches('/')),
    })
}

/// First run: use a whystack clone that is already there, or clone one into a new folder.
pub fn setup_json(body: &str) -> Result<String, String> {
    let value: serde_json::Value =
        serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let text = value
        .get("path")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= MAX_PATH)
        .ok_or("enter a folder path")?;
    let dir = expand(text).ok_or("cannot find your home folder")?;
    if !dir.is_absolute() {
        return Err("enter a full path, such as ~/.whystack".to_string());
    }
    if dir.exists() {
        if !is_repo(&dir) {
            return Err(format!(
                "{text} is not a stack repo. Enter a new folder, or a folder with a roles/ or stack/roles/ folder."
            ));
        }
    } else {
        let out = Command::new("git")
            .args(["clone", "--quiet", REPO_URL])
            .arg(&dir)
            // With no terminal, git must fail at once and not wait for a password.
            .env("GIT_TERMINAL_PROMPT", "0")
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("cannot run git: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "git clone failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
    }
    let file = config_file().ok_or("cannot find your home folder")?;
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("cannot make {}: {e}", short(parent)))?;
    }
    fs::write(&file, format!("{}\n", dir.display()))
        .map_err(|e| format!("cannot write {}: {e}", short(&file)))?;
    // bin/whystack links with the real path, so the page compares links against the real path too.
    let dir = fs::canonicalize(&dir).map_err(|e| format!("cannot read {text}: {e}"))?;
    *ROOT.write().unwrap_or_else(|p| p.into_inner()) = Some(dir.clone());
    Ok(json!({ "repo": short(&dir) }).to_string())
}
