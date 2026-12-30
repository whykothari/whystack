use super::*;
use std::os::unix::fs::symlink;

pub fn place_now(src: &Path, dst: &Path, state: &Path, say: &mut Vec<Line>) -> Result<Option<PathBuf>, String> {
    if fs::read_link(dst).is_ok_and(|t| t == src) {
        return Ok(None);
    }
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let meta = fs::symlink_metadata(dst);
    let mut moved = None;
    if meta.as_ref().is_ok_and(|m| m.file_type().is_symlink()) {
        fs::remove_file(dst).map_err(|e| e.to_string())?;
    } else if meta.is_ok() {
        let home = whystack_stack::find_stack::home().unwrap_or_default();
        let rel = dst.strip_prefix(&home).or_else(|_| dst.strip_prefix("/")).unwrap_or(dst);
        let stamp = run_program::run_ok(Spec::new("date").arg("+%Y%m%d-%H%M%S")).unwrap_or_default();
        let backup = state.join("backup").join(stamp.trim()).join(rel);
        if let Some(parent) = backup.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::rename(dst, &backup).map_err(|e| e.to_string())?;
        say.push(Line::Say(format!("moved {} to {}", dst.display(), backup.display())));
        moved = Some(backup);
    }
    symlink(src, dst).map_err(|e| format!("cannot link {}: {e}", dst.display()))?;
    Ok(moved)
}

pub fn undo_place(from: &Path, to: &Path, out: &mut Vec<Line>) -> Result<(), String> {
    match fs::symlink_metadata(to) {
        Ok(m) if m.file_type().is_symlink() => {
            fs::remove_file(to).map_err(|e| format!("cannot remove {}: {e}", short(to)))?;
        }
        Ok(_) => {
            out.push(Line::Say(format!(
                "{} is no link now, so it stays. The old copy is in {}",
                short(to),
                short(from)
            )));
            return Ok(());
        }
        Err(_) => {}
    }
    fs::rename(from, to).map_err(|e| format!("cannot move {} back: {e}", short(from)))
}

pub fn put_back(from: &Path, to: &Path) -> Result<run_acts::Undo, String> {
    let src = fs::read_link(to).ok();
    if src.is_some() {
        fs::remove_file(to).map_err(|e| format!("cannot remove {}: {e}", short(to)))?;
    } else if fs::symlink_metadata(to).is_ok() {
        return Err(format!("{} is no link now, so whystack does not replace it", short(to)));
    }
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("cannot make {}: {e}", short(parent)))?;
    }
    fs::rename(from, to).map_err(|e| format!("cannot move {} back: {e}", short(from)))?;
    Ok(run_acts::Undo::Hide { path: to.to_path_buf(), backup: from.to_path_buf(), src })
}

pub fn hide(path: &Path, backup: &Path, src: Option<&Path>) -> Result<(), String> {
    if let Some(parent) = backup.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("cannot make {}: {e}", short(parent)))?;
    }
    fs::rename(path, backup).map_err(|e| format!("cannot move {} to the backup: {e}", short(path)))?;
    match src {
        Some(src) => symlink(src, path).map_err(|e| format!("cannot link {}: {e}", short(path))),
        None => Ok(()),
    }
}
