use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

const MAX_PATH: usize = 1024;
pub const CLI_LIMIT: std::time::Duration = std::time::Duration::from_secs(600);

static SKIP_OWN: AtomicBool = AtomicBool::new(false);

pub use whystack_base::whystack_folders::{home, in_home, whystack_home};
use whystack_base::whystack_folders::{home_stack, is_stack};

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
    let bin = repo.join("bin/whystack");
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

pub fn load() {
    let own = if SKIP_OWN.load(Ordering::Relaxed) { None } else { own_stack() };
    whystack_base::whystack_folders::set_stack_root(own.or_else(home_stack));
}

pub fn set_root(dir: &Path) {
    SKIP_OWN.store(true, Ordering::Relaxed);
    whystack_base::whystack_folders::set_stack_root(fs::canonicalize(dir).ok());
}

pub fn starter() -> Option<PathBuf> {
    if let Some(bin) = std::env::var_os("WHYSTACK_BIN") {
        return Some(PathBuf::from(bin));
    }
    let exe = std::env::current_exe().ok()?;
    let beside = exe.parent().map(|dir| dir.join("whystack"));
    let in_clone = exe.ancestors().nth(3).map(|top| top.join("bin/whystack"));
    [beside, in_clone]
        .into_iter()
        .flatten()
        .find(|path| path.is_file())
        .and_then(|path| fs::canonicalize(path).ok())
}

pub fn clone_mcp(starter: &Path) -> Option<PathBuf> {
    let built = starter.ancestors().nth(2)?.join("target/release/whystack-mcp");
    built.is_file().then_some(built)
}

pub fn cli_root(exe: &Path) -> Result<PathBuf, String> {
    let from = std::env::var_os("WHYSTACK_BIN").map(PathBuf::from);
    let real = std::fs::canonicalize(exe).unwrap_or_else(|_| exe.to_path_buf());
    let clone = from
        .as_deref()
        .unwrap_or(&real)
        .parent()
        .and_then(|d| {
            whystack_base::run_program::run_ok(
                whystack_base::run_program::Spec::new("git")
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
    Err("no stack found. Run whystack init to make ~/.whystack/stack, or whystack ui".to_string())
}

pub fn root() -> Result<PathBuf, String> {
    whystack_base::whystack_folders::stack_root().ok_or_else(|| "no stack is set up yet".to_string())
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
    let out = whystack_base::run_program::run(
        whystack_base::run_program::Spec::new(cli())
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
    if let Err(e) = whystack_base::page_settings::stack_changed() {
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

    #[test]
    fn a_linked_program_finds_its_clone() {
        let top = std::env::temp_dir().join(format!("whystack-clone-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&top);
        let (clone, bin) = (top.join("clone"), top.join("bin"));
        std::fs::create_dir_all(clone.join("stack/roles")).unwrap();
        std::fs::create_dir_all(clone.join("target/release")).unwrap();
        std::fs::create_dir_all(&bin).unwrap();
        whystack_base::run_program::run_ok(whystack_base::run_program::Spec::new("git").arg("init").arg("-q").arg(&clone)).unwrap();
        let program = clone.join("target/release/whystack-mcp");
        std::fs::write(&program, "").unwrap();
        std::os::unix::fs::symlink(&program, bin.join("whystack-mcp")).unwrap();
        let found = cli_root(&bin.join("whystack-mcp")).unwrap();
        assert_eq!(std::fs::canonicalize(found).unwrap(), std::fs::canonicalize(clone.join("stack")).unwrap());
        let _ = std::fs::remove_dir_all(&top);
    }
}
