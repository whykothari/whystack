use crate::device::HISTORY;
use crate::device::adapters::links;
use crate::utils::{change_history, change_lock, undo_files::rollback_stale};
use std::fs::{self, File};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use whystack_base::run_lock::{hold, lock_in, owner_alive};
use whystack_base::run_program::{Spec, run_ok};
use whystack_base::{database, encryption::random_hex, whystack_folders::state_dir};
use whystack_providers::agents::{AGENTS, acts};
use whystack_stack::find_stack::{self, short};

pub const ROOM: &str = ".whystack-import.";
pub const KIND: &str = "import";
const MARK: &str = ".git/whystack-import";

pub struct Room {
    pub dir: PathBuf,
    _lock: File,
}

impl Room {
    pub fn new(parent: &Path) -> Result<Room, String> {
        let parent = fs::canonicalize(parent).map_err(|e| format!("cannot read {}: {e}", parent.display()))?;
        for old in fs::read_dir(&parent).into_iter().flatten().flatten() {
            if old.file_name().to_string_lossy().starts_with(ROOM)
                && old.file_type().is_ok_and(|t| t.is_dir())
                && owner_alive(&lock_in(&old.path())) == Some(false)
            {
                let _ = fs::remove_dir_all(old.path());
            }
        }
        let dir = parent.join(format!("{ROOM}{}", random_hex(8)?));
        fs::DirBuilder::new().mode(0o700).create(&dir).map_err(|e| format!("cannot make {}: {e}", dir.display()))?;
        let lock = hold(&lock_in(&dir)).inspect_err(|_| drop(fs::remove_dir_all(&dir)))?;
        Ok(Room { dir, _lock: lock })
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn git(dir: &Path, args: &[&str]) -> Option<String> {
    run_ok(Spec::new("git").arg("-C").arg(dir).args(args)).map(|text| text.trim().to_string())
}

fn head(dir: &Path) -> Option<String> {
    git(dir, &["rev-parse", "HEAD"])
}

pub fn mark(stack: &Path) -> Result<File, String> {
    let commit = head(stack).ok_or("cannot read the first commit of the new stack")?;
    let path = stack.join(MARK);
    fs::write(&path, commit).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    hold(&path)
}

pub fn unmark(stack: &Path) {
    let _ = fs::remove_file(stack.join(MARK));
}

fn half_made(stack: &Path) -> bool {
    let path = stack.join(MARK);
    let Ok(commit) = fs::read_to_string(&path) else { return false };
    owner_alive(&path) == Some(false)
        && head(stack) == Some(commit)
        && git(stack, &["status", "--porcelain", "--ignored"]).is_some_and(|text| text.is_empty())
}

pub fn linked(home: &Path, stack: &Path) -> bool {
    let real = fs::canonicalize(stack).unwrap_or_else(|_| stack.to_path_buf());
    let skills = AGENTS.iter().filter_map(|a| acts(a.id).home_setup().skills).flatten();
    let folders = skills.chain(links::SCAN).flat_map(|dir| fs::read_dir(home.join(dir)).into_iter().flatten());
    let files = links::destinations(stack, home).into_iter().map(|(_, dst)| dst);
    folders
        .flatten()
        .map(|e| e.path())
        .chain(files)
        .filter_map(|path| fs::read_link(path).ok())
        .any(|to| to.starts_with(&real) || to.starts_with(stack))
}

pub fn clear(home: &Path, stack: &Path) -> Result<(), String> {
    if !half_made(stack) {
        return Ok(());
    }
    find_stack::load();
    let state = state_dir()?;
    let _lock = change_lock::lock(&state)?;
    let mut in_part = false;
    if state.join(database::FILE).is_file() {
        let db = database::open_in(&state)?;
        rollback_stale(&db, &state)?;
        in_part = change_history::crash_left_files(&db, HISTORY, KIND)?;
    }
    if in_part || linked(home, stack) {
        return Err(format!(
            "a setup stopped half way, and your files can still use {}. Run whystack link to finish it",
            short(stack)
        ));
    }
    fs::remove_dir_all(stack).map_err(|e| format!("cannot remove {}: {e}", short(stack)))?;
    find_stack::load();
    Ok(())
}
