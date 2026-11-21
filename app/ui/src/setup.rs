//! Where the stack is. Both whystack commands look first in the whystack home, ~/.whystack, then in ~/.config/whystack/repo.
//! The whystack repo keeps its stack in stack/, next to app/. A stack repo of its own keeps it at the top.

use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::RwLock;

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

/// A git URL that git clone takes as a URL, never as an option or a local path.
fn git_url(text: &str) -> Result<&str, String> {
    let ok =
        (text.starts_with("https://") || text.starts_with("ssh://") || text.starts_with("git@"))
            && text.len() <= MAX_PATH
            && !text.chars().any(|c| c.is_whitespace() || c.is_control());
    if ok {
        Ok(text)
    } else {
        Err("enter a git URL that starts with https://, ssh://, or git@".to_string())
    }
}

/// The whystack command that runs for the page. It comes from the app, never from the stack in use, because a
/// stack is data and its files must not run. In order: bin/whystack of the clone that this binary was built from,
/// when that is a real whystack checkout (for development), then ~/.local/bin/whystack, then whystack on PATH.
pub fn cli() -> PathBuf {
    let installed = home().map(|h| h.join(".local/bin/whystack"));
    [own_cli(), installed]
        .into_iter()
        .flatten()
        .find(|path| path.is_file())
        .unwrap_or_else(|| PathBuf::from("whystack"))
}

/// app/bin/whystack of the clone that this binary was built from, when that clone is still a whystack checkout:
/// app/ui with this crate, app/bin/whystack, and the stack in stack/.
fn own_cli() -> Option<PathBuf> {
    let ui = Path::new(env!("CARGO_MANIFEST_DIR"));
    let repo = ui.ancestors().nth(2)?;
    let manifest = fs::read_to_string(ui.join("Cargo.toml")).ok()?;
    let ours = manifest.contains(&format!("name = \"{}\"", env!("CARGO_PKG_NAME")));
    let bin = repo.join("app/bin/whystack");
    (ours && repo.join("stack/roles").is_dir() && bin.is_file()).then_some(bin)
}

/// --first-run: show the first-run page even in a build from a clone, to test it with a scratch HOME.
pub fn forget_own() {
    let from_config = config_file().is_some_and(|f| f.exists());
    if !from_config && !in_home() {
        *ROOT.write().unwrap_or_else(|p| p.into_inner()) = None;
    }
}

/// The user's whystack home: $WHYSTACK_HOME, else ~/.whystack. It can be a folder or a link to one.
/// A relative $WHYSTACK_HOME means nothing to an app with no fixed folder, so the app ignores it. bin/whystack refuses it.
pub fn whystack_home() -> Option<PathBuf> {
    match std::env::var_os("WHYSTACK_HOME") {
        Some(dir) if Path::new(&dir).is_absolute() => Some(PathBuf::from(dir)),
        _ => home().map(|h| h.join(".whystack")),
    }
}

/// True when the stack in use is the whystack home. Then machine files go in its state/ and projects/ folders.
/// An old whystack clone at ~/.whystack has stack/roles, not roles/, so it is not a home.
pub fn in_home() -> bool {
    let home = whystack_home()
        .and_then(|dir| fs::canonicalize(dir).ok())
        .filter(|dir| dir.join("roles").is_dir());
    home.is_some() && root().ok() == home
}

/// The whystack home wins, as in bin/whystack. Until a user has one, the config file comes next,
/// and a build from a clone falls back to that clone. All use the real path, as bin/whystack does with pwd -P.
pub fn load() {
    let from_home = whystack_home()
        .and_then(|dir| fs::canonicalize(dir).ok())
        .filter(|dir| dir.join("roles").is_dir());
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
    *ROOT.write().unwrap_or_else(|p| p.into_inner()) = from_home.or(from_config).or(own);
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

/// First run makes the whystack home with whystack init, so the page and the command make the same stack. Three kinds:
/// "default": copy the default stack that ships with whystack.
/// "empty": make a bare stack: roles/core, tools/, agents/, and both marketplaces.
/// "own": clone a stack from a git URL, or link the home to a stack folder on this computer.
pub fn setup_json(body: &str) -> Result<String, String> {
    let value: serde_json::Value =
        serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let field = |key: &str| {
        value
            .get(key)
            .and_then(|v| v.as_str())
            .map(str::trim)
            .unwrap_or("")
    };
    let target = whystack_home().ok_or("cannot find your home folder")?;
    let from;
    let args: Vec<&str> = match field("kind") {
        "default" => vec!["init", "--default"],
        "empty" => vec!["init", "--empty"],
        "own" => {
            let text = Some(field("from"))
                .filter(|s| !s.is_empty() && s.len() <= MAX_PATH)
                .ok_or("enter the git URL of your stack, or its folder on this computer")?;
            from = if text.contains("://") || text.starts_with("git@") {
                git_url(text)?.to_string()
            } else {
                let dir = expand(text).ok_or("cannot find your home folder")?;
                if !dir.is_absolute() {
                    return Err("enter a full path, such as ~/stack".to_string());
                }
                if !dir.join("roles").is_dir() {
                    return Err(format!(
                        "{text} has no roles/ folder, so it is not a stack."
                    ));
                }
                dir.display().to_string()
            };
            vec!["init", "--from", &from]
        }
        other => return Err(format!("unknown kind {other}")),
    };
    let home_text = target.to_str().ok_or("the home path is not valid UTF-8")?;
    let mut args = args;
    args.push(home_text);
    let out = Command::new(cli())
        .args(&args)
        // With no terminal, git must fail at once and not wait for a password.
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cannot run whystack: {e}. Install it again."))?;
    let output = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    // The page shows paths inside home as ~/..., so it shows no user name.
    let mut output = output.trim().replace("whystack: ", "");
    if let Some(h) = home().and_then(|h| h.to_str().map(str::to_string)) {
        output = output.replace(&format!("{h}/"), "~/");
    }
    if !out.status.success() {
        return Err(output);
    }
    load();
    // The state folder is now in the new home, so /whystack finds the page secret there.
    if let Err(e) = crate::save_token() {
        eprintln!("whystack-ui: {e}");
    }
    let dir = root().ok().filter(|_| in_home()).ok_or_else(|| {
        format!(
            "{output}. The stack has no roles/ folder at its top, so whystack cannot use it yet."
        )
    })?;
    Ok(json!({ "repo": short(&dir), "output": output }).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls() {
        assert!(git_url("https://github.com/a/b.git").is_ok());
        assert!(git_url("git@github.com:a/b.git").is_ok());
        assert!(git_url("--upload-pack=x").is_err());
        assert!(git_url("/local/path").is_err());
        assert!(git_url("https://a b").is_err());
    }
}
