//! Saves a file in one step: write a temp file next to it, then rename it over the old file.
//! A failed write leaves the old file whole. Each temp name is unique, so two saves at once do not collide.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static COUNT: AtomicU64 = AtomicU64::new(0);

fn temp_for(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy())
        .unwrap_or_default();
    let n = COUNT.fetch_add(1, Ordering::Relaxed);
    path.with_file_name(format!(".{name}.{}.{n}.tmp", std::process::id()))
}

/// Writes text to path in one step. The new file keeps the permissions of the old file.
/// With mode, the new file has that Unix mode from its creation, such as 0o600 for a file with secrets.
pub fn write(path: &Path, text: impl AsRef<[u8]>, mode: Option<u32>) -> io::Result<()> {
    let temp = temp_for(path);
    let result = (|| {
        let old = fs::metadata(path).ok();
        let mut open = fs::OpenOptions::new();
        open.write(true).create_new(true);
        // The temp file is closed to others from its creation, before any text is in it: it has the mode, or
        // 0600 until it gets the mode of the old file. A new file with no mode gets the usual mode of the umask.
        #[cfg(unix)]
        if let Some(start) = mode.or(old.as_ref().map(|_| 0o600)) {
            use std::os::unix::fs::OpenOptionsExt;
            open.mode(start);
        }
        open.open(&temp)?.write_all(text.as_ref())?;
        if let Some(mode) = mode {
            // The umask can take bits away from the mode at create, so it is set again.
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&temp, fs::Permissions::from_mode(mode))?;
            }
            #[cfg(not(unix))]
            let _ = mode;
        } else if let Some(meta) = old {
            fs::set_permissions(&temp, meta.permissions())?;
        }
        fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_the_file_and_leaves_no_temp() {
        let dir = std::env::temp_dir().join(format!("whystack-atomic-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.toml");
        fs::write(&file, "old").unwrap();
        write(&file, "new", None).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "new");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        assert_ne!(temp_for(&file), temp_for(&file));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn keeps_the_old_mode_or_sets_a_new_one() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("whystack-atomic-mode-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("b.json");
        fs::write(&file, "{}").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o640)).unwrap();
        write(&file, "{ }", None).unwrap();
        assert_eq!(
            fs::metadata(&file).unwrap().permissions().mode() & 0o777,
            0o640
        );
        write(&file, "{}", Some(0o600)).unwrap();
        assert_eq!(
            fs::metadata(&file).unwrap().permissions().mode() & 0o777,
            0o600
        );
        fs::remove_dir_all(&dir).unwrap();
    }
}
