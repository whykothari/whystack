//! Where the stack is. A build from a whystack clone uses stack/ of that clone, a clone of whystack-default.
//! Else both whystack commands use stack/ of the whystack home, ~/.whystack/stack.

use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::RwLock;

const MAX_PATH: usize = 1024;

static ROOT: RwLock<Option<PathBuf>> = RwLock::new(None);
static SKIP_OWN: AtomicBool = AtomicBool::new(false);

pub fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

fn is_stack(dir: &Path) -> bool {
    dir.join("roles").is_dir()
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
/// app/ui with this crate, app/bin/whystack, and a stack in stack/ of the main clone.
pub fn own_cli() -> Option<PathBuf> {
    let ui = Path::new(env!("CARGO_MANIFEST_DIR"));
    let repo = ui.ancestors().nth(2)?;
    let manifest = fs::read_to_string(ui.join("Cargo.toml")).ok()?;
    let ours = manifest.contains(&format!("name = \"{}\"", env!("CARGO_PKG_NAME")));
    let bin = repo.join("app/bin/whystack");
    (ours && own_stack().is_some() && bin.is_file()).then_some(bin)
}

/// stack/ of the clone that this binary was built from. A worktree has no stack/ of its own, so it uses the
/// stack of the main clone, as bin/whystack does.
fn own_stack() -> Option<PathBuf> {
    // A build from a clone runs in app/ui, two folders down from the repo.
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2)?;
    let repo = crate::repo::main_clone(repo).unwrap_or_else(|| repo.to_path_buf());
    fs::canonicalize(repo.join("stack"))
        .ok()
        .filter(|dir| is_stack(dir))
}

/// --first-run: show the first-run page even in a build from a clone, to test it with a scratch HOME.
pub fn forget_own() {
    SKIP_OWN.store(true, Ordering::Relaxed);
    load();
}

/// The user's whystack home: $WHYSTACK_HOME, else ~/.whystack. It can be a folder or a link to one.
/// A relative $WHYSTACK_HOME means nothing to an app with no fixed folder, so the app ignores it. bin/whystack refuses it.
pub fn whystack_home() -> Option<PathBuf> {
    match std::env::var_os("WHYSTACK_HOME") {
        Some(dir) if Path::new(&dir).is_absolute() => Some(PathBuf::from(dir)),
        _ => home().map(|h| h.join(".whystack")),
    }
}

/// stack/ of the whystack home, by its real path, when it holds a stack.
fn home_stack() -> Option<PathBuf> {
    whystack_home()
        .and_then(|dir| fs::canonicalize(dir.join("stack")).ok())
        .filter(|dir| is_stack(dir))
}

/// True when the stack in use is the one in the whystack home. Then machine files go in the state/ and projects/
/// folders of the home, next to the stack.
pub fn in_home() -> bool {
    let home = home_stack();
    home.is_some() && root().ok() == home
}

/// stack/ of the clone wins, as in bin/whystack, then stack/ of the home. Both use the real path, as bin/whystack
/// does with pwd -P.
pub fn load() {
    let own = own_stack().filter(|_| !SKIP_OWN.load(Ordering::Relaxed));
    *ROOT.write().unwrap_or_else(|p| p.into_inner()) = own.or_else(home_stack);
}

/// The stack folder, with roles/, tools/, agents/, and the marketplaces. It is a git repo of its own.
pub fn root() -> Result<PathBuf, String> {
    ROOT.read()
        .unwrap_or_else(|p| p.into_inner())
        .clone()
        .ok_or_else(|| "no stack is set up yet".to_string())
}

pub fn stack() -> Result<PathBuf, String> {
    root()
}

/// First run makes ~/.whystack/stack with whystack init, so the page and the command make the same stack. Three kinds:
/// "default": clone whystack-default from GitHub.
/// "empty": make a bare stack: roles/core, tools/, agents/, and both marketplaces.
/// "own": clone a stack from a git URL, or link ~/.whystack/stack to a stack folder on this computer.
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
                if !is_stack(&dir) {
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
