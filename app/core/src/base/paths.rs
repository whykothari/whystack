use crate::setup::home;
use std::path::PathBuf;

pub const OSASCRIPT: &str = "/usr/bin/osascript";

pub fn home_dir() -> Result<PathBuf, String> {
    home().ok_or_else(|| "cannot find your home folder".to_string())
}
pub fn state_dir() -> Result<PathBuf, String> {
    if crate::setup::in_home() {
        return home_dir_of("state");
    }
    match std::env::var_os("XDG_STATE_HOME") {
        Some(dir) if !dir.is_empty() => Ok(PathBuf::from(dir).join("whystack")),
        _ => Ok(home_dir()?.join(".local/state/whystack")),
    }
}

pub fn home_dir_of(name: &str) -> Result<PathBuf, String> {
    crate::setup::whystack_home()
        .map(|dir| dir.join(name))
        .ok_or_else(|| "cannot find your home folder".to_string())
}
