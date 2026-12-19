use std::fs;
use std::path::Path;
use whystack_base::run_program::{self, Spec};
use whystack_engine::new_stack::{own_history, write_default, write_empty};
use whystack_stack::find_stack;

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

fn clone_stack(url: &str, into: &Path) -> Result<(), String> {
    let out = run_program::run(
        Spec::new("git")
            .env("GIT_TERMINAL_PROMPT", "0")
            .args(["clone", "--quiet", "--", url])
            .arg(into)
            .limit(find_stack::CLI_LIMIT),
    )
    .map_err(|e| format!("cannot clone {url}: {e}. Nothing changed."))?;
    if out.ok {
        Ok(())
    } else {
        Err(format!(
            "cannot clone {url}. If the repo is private, sign git in to GitHub first, then try again. Nothing changed."
        ))
    }
}

fn put(kind: Kind, home: &Path, dir: &Path) -> Result<(), String> {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let new = home.join(format!(".stack-clone.{}{stamp}", std::process::id()));
    fs::create_dir(&new).map_err(|e| format!("cannot make {}: {e}", new.display()))?;
    let lock = whystack_base::run_lock::hold(&whystack_base::run_lock::lock_in(&new))?;
    let into = new.join("stack");
    let made = match &kind {
        Kind::Default => write_default(&into),
        Kind::Empty => write_empty(&into),
        Kind::From(url) => clone_stack(url, &into),
    };
    if let Err(e) = made {
        let _ = fs::remove_dir_all(&new);
        return Err(e);
    }
    let checked = if let Kind::From(url) = &kind {
        if into.join("roles").is_dir() {
            Ok(())
        } else {
            Err(format!("{url} has no roles/ folder at its top, so it is not a stack. Nothing changed."))
        }
    } else {
        own_history(&into)
    };
    if let Err(e) = checked {
        let _ = fs::remove_dir_all(&new);
        return Err(e);
    }
    clear(dir);
    fs::rename(&into, dir).map_err(|e| format!("cannot move the stack to {}: {e}", dir.display()))?;
    drop(lock);
    let _ = fs::remove_dir_all(&new);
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
    if fs::read_dir(&dir).is_ok_and(|mut d| d.next().is_some()) {
        return Err(format!("{} is not empty", dir.display()));
    }
    fs::create_dir_all(&home).map_err(|e| format!("cannot make {}: {e}", home.display()))?;
    let mut said = Vec::new();
    match kind {
        Kind::From(from) if !["https://", "ssh://", "git@"].iter().any(|p| from.starts_with(p)) => {
            said.push(link_to(&from, &dir)?)
        }
        kind => put(kind, &home, &dir)?,
    }
    said.push(format!("put your stack in {}. Run whystack check", find_stack::short(&dir)));
    Ok(said)
}
