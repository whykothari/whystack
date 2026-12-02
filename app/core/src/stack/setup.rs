use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::RwLock;
use std::sync::atomic::{AtomicBool, Ordering};

const MAX_PATH: usize = 1024;
pub const CLI_LIMIT: std::time::Duration = std::time::Duration::from_secs(600);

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

pub fn short(path: &Path) -> String {
    match home().and_then(|h| path.strip_prefix(h).ok().map(Path::to_path_buf)) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_string(),
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}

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

pub fn cli() -> PathBuf {
    let installed = home().map(|h| h.join(".local/bin/whystack"));
    [own_cli(), installed]
        .into_iter()
        .flatten()
        .find(|path| path.is_file())
        .unwrap_or_else(|| PathBuf::from("whystack"))
}

pub fn own_cli() -> Option<PathBuf> {
    let ui = Path::new(env!("CARGO_MANIFEST_DIR"));
    let repo = ui.ancestors().nth(2)?;
    let manifest = fs::read_to_string(ui.join("Cargo.toml")).ok()?;
    let ours = manifest.contains(&format!("name = \"{}\"", env!("CARGO_PKG_NAME")));
    let bin = repo.join("app/bin/whystack");
    (ours && own_stack().is_some() && bin.is_file()).then_some(bin)
}

fn own_stack() -> Option<PathBuf> {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2)?;
    let repo = crate::repo::main_clone(repo).unwrap_or_else(|| repo.to_path_buf());
    fs::canonicalize(repo.join("stack"))
        .ok()
        .filter(|dir| is_stack(dir))
}

pub fn forget_own() {
    SKIP_OWN.store(true, Ordering::Relaxed);
    load();
}

pub fn whystack_home() -> Option<PathBuf> {
    match std::env::var_os("WHYSTACK_HOME") {
        Some(dir) if Path::new(&dir).is_absolute() => Some(PathBuf::from(dir)),
        _ => home().map(|h| h.join(".whystack")),
    }
}

fn home_stack() -> Option<PathBuf> {
    whystack_home()
        .and_then(|dir| fs::canonicalize(dir.join("stack")).ok())
        .filter(|dir| is_stack(dir))
}

pub fn in_home() -> bool {
    let home = home_stack();
    home.is_some() && root().ok() == home
}

pub fn load() {
    let own = if SKIP_OWN.load(Ordering::Relaxed) { None } else { own_stack() };
    *ROOT.write().unwrap_or_else(|p| p.into_inner()) = own.or_else(home_stack);
}

pub fn set_root(dir: &Path) {
    SKIP_OWN.store(true, Ordering::Relaxed);
    *ROOT.write().unwrap_or_else(|p| p.into_inner()) = fs::canonicalize(dir).ok();
}

pub fn cli_root(exe: &Path) -> Result<PathBuf, String> {
    if let Some(dir) = std::env::var_os("WHYSTACK_STACK").filter(|d| !d.is_empty()) {
        return Ok(PathBuf::from(dir));
    }
    let clone = exe
        .parent()
        .and_then(|d| {
            crate::runner::run_ok(
                crate::runner::Spec::new("git")
                    .arg("-C")
                    .arg(d)
                    .args(["rev-parse", "--path-format=absolute", "--git-common-dir"]),
            )
        })
        .map(|t| PathBuf::from(t.trim().trim_end_matches("/.git")));
    if let Some(stack) = clone.map(|c| c.join("stack")).filter(|s| is_stack(s)) {
        return Ok(stack);
    }
    let home = whystack_home().ok_or("cannot find your home folder")?;
    if is_stack(&home.join("stack")) {
        return Ok(home.join("stack"));
    }
    if is_stack(&home) {
        return Err(format!("{} holds a stack in the old layout, at its top. Move that folder away, then run whystack init or whystack ui to set up the home again", home.display()));
    }
    Err("no stack found. Run whystack init to make ~/.whystack/stack, or whystack ui".to_string())
}

pub fn root() -> Result<PathBuf, String> {
    ROOT.read()
        .unwrap_or_else(|p| p.into_inner())
        .clone()
        .ok_or_else(|| "no stack is set up yet".to_string())
}

pub fn stack() -> Result<PathBuf, String> {
    root()
}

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
    let out = crate::runner::run(
        crate::runner::Spec::new(cli())
            .args(&args)
            .env("GIT_TERMINAL_PROMPT", "0")
            .limit(CLI_LIMIT)
            .with_stderr(),
    )
    .map_err(|e| format!("cannot run whystack: {e}. Install it again."))?;
    let output = format!("{}{}", out.stdout, out.stderr);
    let mut output = output.trim().replace("whystack: ", "");
    if let Some(h) = home().and_then(|h| h.to_str().map(str::to_string)) {
        output = output.replace(&format!("{h}/"), "~/");
    }
    if !out.ok {
        return Err(output);
    }
    load();
    if let Err(e) = crate::page::stack_changed() {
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
