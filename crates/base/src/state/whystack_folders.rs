use std::fs;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

pub const OSASCRIPT: &str = "/usr/bin/osascript";

static STACK_ROOT: RwLock<Option<PathBuf>> = RwLock::new(None);

pub fn home() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    Some(fs::canonicalize(&home).unwrap_or(home))
}

pub fn whystack_home() -> Option<PathBuf> {
    match std::env::var_os("WHYSTACK_HOME") {
        Some(dir) if Path::new(&dir).is_absolute() => Some(PathBuf::from(dir)),
        _ => home().map(|h| h.join(".whystack")),
    }
}

pub fn is_stack(dir: &Path) -> bool {
    dir.join("roles").is_dir()
}

pub fn home_stack() -> Option<PathBuf> {
    whystack_home().and_then(|dir| fs::canonicalize(dir.join("stack")).ok()).filter(|dir| is_stack(dir))
}

pub fn set_stack_root(dir: Option<PathBuf>) {
    *STACK_ROOT.write().unwrap_or_else(|p| p.into_inner()) = dir;
}

pub fn stack_root() -> Option<PathBuf> {
    STACK_ROOT.read().unwrap_or_else(|p| p.into_inner()).clone()
}

pub fn in_home() -> bool {
    let home = home_stack();
    home.is_some() && stack_root() == home
}

pub fn home_dir() -> Result<PathBuf, String> {
    home().ok_or_else(|| "cannot find your home folder".to_string())
}
pub fn state_dir() -> Result<PathBuf, String> {
    if in_home() {
        return home_dir_of("state");
    }
    match std::env::var_os("XDG_STATE_HOME") {
        Some(dir) if !dir.is_empty() => Ok(PathBuf::from(dir).join("whystack")),
        _ => Ok(home_dir()?.join(".local/state/whystack")),
    }
}

pub fn ensure_state_dir() -> Result<PathBuf, String> {
    let dir = state_dir()?;
    fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    Ok(dir)
}

pub fn home_dir_of(name: &str) -> Result<PathBuf, String> {
    whystack_home().map(|dir| dir.join(name)).ok_or_else(|| "cannot find your home folder".to_string())
}
