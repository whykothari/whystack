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

fn own_cli() -> Option<PathBuf> {
    let ui = Path::new(env!("CARGO_MANIFEST_DIR"));
    let repo = ui.ancestors().nth(2)?;
    let manifest = fs::read_to_string(ui.join("Cargo.toml")).ok()?;
    let ours = manifest.contains(&format!("name = \"{}\"", env!("CARGO_PKG_NAME")));
    let bin = repo.join("app/bin/whystack");
    (ours && repo.join("stack/roles").is_dir() && bin.is_file()).then_some(bin)
}

pub fn forget_own() {
    let from_config = config_file().is_some_and(|f| f.exists());
    if !from_config && !in_home() {
        *ROOT.write().unwrap_or_else(|p| p.into_inner()) = None;
    }
}

pub fn whystack_home() -> Option<PathBuf> {
    match std::env::var_os("WHYSTACK_HOME") {
        Some(dir) if Path::new(&dir).is_absolute() => Some(PathBuf::from(dir)),
        _ => home().map(|h| h.join(".whystack")),
    }
}

pub fn in_home() -> bool {
    let home = home_stack();
    home.is_some() && root().ok() == home
}

fn home_stack() -> Option<PathBuf> {
    whystack_home()
        .and_then(|dir| fs::canonicalize(dir).ok())
        .filter(|dir| dir.join("roles").is_dir())
}

pub fn load() {
    let from_config = config_file()
        .and_then(|file| fs::read_to_string(file).ok())
        .and_then(|text| expand(&text))
        .and_then(|dir| fs::canonicalize(dir).ok())
        .filter(|dir| is_repo(dir));
    let own = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .and_then(|dir| fs::canonicalize(dir).ok())
        .filter(|dir| is_repo(dir));
    *ROOT.write().unwrap_or_else(|p| p.into_inner()) = home_stack().or(from_config).or(own);
}

pub fn root() -> Result<PathBuf, String> {
    ROOT.read()
        .unwrap_or_else(|p| p.into_inner())
        .clone()
        .ok_or_else(|| "no whystack repo is set up yet".to_string())
}

pub fn stack() -> Result<PathBuf, String> {
    let repo = root()?;
    Ok(match stack_prefix(&repo) {
        "" => repo,
        prefix => repo.join(prefix.trim_end_matches('/')),
    })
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
    let target = whystack_home().ok_or("cannot find your home folder")?;
    let from;
    let mut args: Vec<&str> = match field("kind") {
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
    args.push(home_text);
    let out = Command::new(cli())
        .args(&args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cannot run whystack: {e}. Install it again."))?;
    let output = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let mut output = output.trim().replace("whystack: ", "");
    if let Some(h) = home().and_then(|h| h.to_str().map(str::to_string)) {
        output = output.replace(&format!("{h}/"), "~/");
    }
    if !out.status.success() {
        return Err(output);
    }
    load();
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
