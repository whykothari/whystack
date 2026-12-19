use super::*;

pub static RUN: Mutex<()> = Mutex::new(());

pub const LOCK_FILE: &str = "write.lock";

pub const LOCK_WAIT: std::time::Duration = std::time::Duration::from_secs(30);

pub const WRITERS: [&str; 5] = ["link", "deps", "mode", "init", "refresh"];

pub struct RunLock {
    pub _run: MutexGuard<'static, ()>,
    pub file: Option<fs::File>,
}

impl RunLock {
    pub fn holds_file(&self) -> bool {
        self.file.is_some()
    }
}

pub fn one_at_a_time() -> RunLock {
    RunLock { _run: RUN.lock().unwrap_or_else(|poisoned| poisoned.into_inner()), file: None }
}

pub fn stack_writer() -> Result<RunLock, String> {
    let mut lock = one_at_a_time();
    if std::env::var_os("WHYSTACK_LOCKED").is_some_and(|v| v == "1") {
        return Ok(lock);
    }
    let path = whystack_base::whystack_folders::ensure_state_dir()?.join(LOCK_FILE);
    if fs::symlink_metadata(&path).is_ok_and(|m| !m.is_file()) {
        return Err(format!(
            "{LOCK_FILE} in the state folder is not a plain file, so the page does not use it; remove it"
        ));
    }
    let file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| format!("cannot open the lock {LOCK_FILE}: {e}"))?;
    let start = std::time::Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => break,
            Err(fs::TryLockError::WouldBlock) if start.elapsed() < LOCK_WAIT => {
                thread::sleep(std::time::Duration::from_millis(100))
            }
            Err(fs::TryLockError::WouldBlock) => {
                return Err(format!(
                    "another whystack holds {LOCK_FILE} in the state folder. Wait for it to finish, then try again"
                ));
            }
            Err(fs::TryLockError::Error(e)) => {
                return Err(format!("cannot lock {LOCK_FILE}: {e}"));
            }
        }
    }
    lock.file = Some(file);
    Ok(lock)
}
