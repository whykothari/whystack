use std::fs::{self, File, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

static PURGING: AtomicBool = AtomicBool::new(false);

pub const CLOSED: &str = "whystack purge is running, so whystack does nothing now. Try again after it ends";

pub struct Purge {
    _file: File,
    path: PathBuf,
}

impl Drop for Purge {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
        PURGING.store(false, Ordering::SeqCst);
    }
}

pub fn path_for(state: &Path) -> PathBuf {
    let name = state.file_name().map_or_else(|| "state".into(), |n| n.to_string_lossy().into_owned());
    state.with_file_name(format!("{name}.purge.lock"))
}

fn open(path: &Path) -> Result<File, String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("cannot make {}: {e}", parent.display()))?;
    }
    fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| format!("cannot open the purge lock: {e}"))
}

pub fn hold(state: &Path) -> Result<Purge, String> {
    let path = path_for(state);
    let file = open(&path)?;
    file.lock().map_err(|e| format!("cannot take the purge lock: {e}"))?;
    PURGING.store(true, Ordering::SeqCst);
    Ok(Purge { _file: file, path })
}

fn shared(file: File) -> Result<File, String> {
    match file.try_lock_shared() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => Err(CLOSED.to_string()),
        Err(TryLockError::Error(e)) => Err(format!("cannot take the purge lock: {e}")),
    }
}

pub fn share(state: &Path) -> Result<Option<File>, String> {
    if PURGING.load(Ordering::SeqCst) {
        return Ok(None);
    }
    shared(open(&path_for(state))?).map(Some)
}

pub fn gate() -> Result<(), String> {
    if PURGING.load(Ordering::SeqCst) {
        return Ok(());
    }
    match File::open(path_for(&super::whystack_folders::state_dir()?)) {
        Ok(file) => shared(file).map(drop),
        Err(_) => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_change_stops_while_purge_runs() {
        let state = std::env::temp_dir().join(format!("whystack-purge-lock-{}", std::process::id())).join("state");
        let path = path_for(&state);
        assert_eq!(path.file_name().unwrap(), "state.purge.lock");
        let purge = hold(&state).unwrap();
        assert!(share(&state).unwrap().is_none());
        let other = fs::OpenOptions::new().append(true).open(&path).unwrap();
        assert_eq!(shared(other).unwrap_err(), CLOSED);
        drop(purge);
        assert!(!path.exists());
        assert!(share(&state).unwrap().is_some());
        let _ = fs::remove_dir_all(state.parent().unwrap());
    }
}
