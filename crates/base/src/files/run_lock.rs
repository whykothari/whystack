use std::fs::{self, File, TryLockError};
use std::path::{Path, PathBuf};

pub const LOCK: &str = ".whystack-run.lock";

pub fn lock_in(dir: &Path) -> PathBuf {
    dir.join(LOCK)
}

pub fn hold(path: &Path) -> Result<File, String> {
    let file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    file.try_lock().map_err(|e| format!("cannot lock {}: {e}", path.display()))?;
    Ok(file)
}

pub fn owner_alive(path: &Path) -> Option<bool> {
    let file = fs::OpenOptions::new().append(true).open(path).ok()?;
    match file.try_lock() {
        Ok(()) => Some(false),
        Err(TryLockError::WouldBlock) => Some(true),
        Err(TryLockError::Error(_)) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_lock_marks_its_owner_alive() {
        let dir = std::env::temp_dir().join(format!("whystack-run-lock-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = lock_in(&dir);
        assert_eq!(owner_alive(&path), None);
        let held = hold(&path).unwrap();
        assert_eq!(owner_alive(&path), Some(true));
        drop(held);
        assert_eq!(owner_alive(&path), Some(false));
        fs::remove_dir_all(&dir).unwrap();
    }
}
