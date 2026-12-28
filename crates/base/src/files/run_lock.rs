use std::fs::{self, File};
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

pub fn wait(path: &Path) -> std::io::Result<File> {
    let file = fs::OpenOptions::new().create(true).append(true).open(path)?;
    file.lock()?;
    Ok(file)
}

pub fn owner_alive(path: &Path) -> Option<bool> {
    let file = match fs::OpenOptions::new().read(true).open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Err(_) => return Some(true),
    };
    Some(!matches!(file.try_lock(), Ok(())))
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
        let freed = (0..50).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(10));
            owner_alive(&path) == Some(false)
        });
        assert!(freed, "a dropped lock is free once a fork of another test thread has run exec");
        let mut perms = fs::metadata(&path).unwrap().permissions();
        std::os::unix::fs::PermissionsExt::set_mode(&mut perms, 0o000);
        fs::set_permissions(&path, perms).unwrap();
        if fs::File::open(&path).is_err() {
            assert_eq!(owner_alive(&path), Some(true), "a lock that cleanup cannot open keeps its folder");
        }
        fs::remove_dir_all(&dir).unwrap();
    }
}
