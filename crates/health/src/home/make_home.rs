use whystack_base::run_program::{self, Spec};
use whystack_stack::find_stack;
use std::fs;
use std::path::Path;

pub const DEFAULT_STACK: &str = "https://github.com/whykothari/whystack-default.git";

pub enum Kind {
    Default,
    Empty,
    From(String),
}

fn clear(dir: &Path) {
    if fs::symlink_metadata(dir).is_ok_and(|m| m.file_type().is_symlink()) {
        let _ = fs::remove_file(dir);
    }
    if dir.is_dir() {
        let _ = fs::remove_dir(dir);
    }
}

fn clone(url: &str, branch: Option<&str>, home: &Path, dir: &Path) -> Result<(), String> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let new = home.join(format!(".stack-clone.{}{stamp}", std::process::id()));
    fs::create_dir(&new).map_err(|e| format!("cannot make {}: {e}", new.display()))?;
    let into = new.join("stack");
    let cloned = run_program::run(
        Spec::new("git")
            .env("GIT_TERMINAL_PROMPT", "0")
            .args(["clone", "--quiet"])
            .args(branch.map(|b| ["--branch", b]).into_iter().flatten())
            .args(["--", url])
            .arg(&into)
            .limit(find_stack::CLI_LIMIT),
    );
    let failed = match cloned {
        Ok(out) if out.ok => None,
        Ok(_) => Some(format!("cannot clone {url}. If the repo is private, sign git in to GitHub first, then try again. Nothing changed.")),
        Err(e) => Some(format!("cannot clone {url}: {e}. Nothing changed.")),
    };
    if let Some(e) = failed {
        let _ = fs::remove_dir_all(&new);
        return Err(e);
    }
    if !into.join("roles").is_dir() {
        let _ = fs::remove_dir_all(&new);
        return Err(format!("{url} has no roles/ folder at its top, so it is not a stack. Nothing changed."));
    }
    clear(dir);
    fs::rename(&into, dir).map_err(|e| format!("cannot move the clone to {}: {e}", dir.display()))?;
    let _ = fs::remove_dir(&new);
    Ok(())
}

fn link_to(from: &str, dir: &Path) -> Result<String, String> {
    let from = match (from.strip_prefix('~'), find_stack::home()) {
        (Some(rest), Some(home)) => format!("{}{rest}", home.display()),
        _ => from.to_string(),
    };
    if !Path::new(&from).join("roles").is_dir() {
        return Err(format!("{from} has no roles/ folder, so it is not a stack"));
    }
    let from = fs::canonicalize(&from).map_err(|e| e.to_string())?;
    clear(dir);
    std::os::unix::fs::symlink(&from, dir).map_err(|e| format!("cannot link {}: {e}", dir.display()))?;
    Ok(format!("linked {} to {}", dir.display(), from.display()))
}

pub fn init(kind: Kind) -> Result<Vec<String>, String> {
    let home = find_stack::whystack_home().ok_or("cannot find your home folder")?;
    let dir = home.join("stack");
    if home.join("roles").is_dir() {
        return Err(format!(
            "{} holds a stack in the old layout, at its top. Run whystack migrate, which moves it to {}",
            home.display(),
            dir.display()
        ));
    }
    if fs::read_dir(&dir).is_ok_and(|mut d| d.next().is_some()) {
        return Err(format!("{} is not empty", dir.display()));
    }
    fs::create_dir_all(&home).map_err(|e| format!("cannot make {}: {e}", home.display()))?;
    let default = std::env::var("WHYSTACK_DEFAULT_STACK").unwrap_or_else(|_| DEFAULT_STACK.to_string());
    let mut said = Vec::new();
    match kind {
        Kind::Default => clone(&default, None, &home, &dir)?,
        Kind::Empty => clone(&default, Some("empty"), &home, &dir)?,
        Kind::From(from) if ["https://", "ssh://", "git@"].iter().any(|p| from.starts_with(p)) => {
            clone(&from, None, &home, &dir)?
        }
        Kind::From(from) => said.push(link_to(&from, &dir)?),
    }
    said.push(format!("put your stack in {}. Run whystack check", find_stack::short(&dir)));
    Ok(said)
}
