use crate::project::{file_name, is_dir_not_link, is_empty_dir, markers};
use whystack_base::run_program::{self, Spec};
use whystack_stack::find_stack::short;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

pub fn worktree_id(dir: &Path) -> Option<String> {
    use std::os::unix::fs::MetadataExt;
    let git_dir = run_program::run_ok(
        Spec::new("git")
            .arg("-C")
            .arg(dir)
            .args(["rev-parse", "--absolute-git-dir"]),
    )?;
    fs::metadata(git_dir.trim())
        .ok()
        .map(|m| m.ino().to_string())
}

pub fn project_id(dir: &Path) -> Option<String> {
    use std::os::unix::fs::MetadataExt;
    match fs::symlink_metadata(dir.join(".git")) {
        Ok(git) if git.is_file() => worktree_id(dir),
        _ => fs::metadata(dir).ok().map(|m| m.ino().to_string()),
    }
}

pub fn is_project(id: &str, dir: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let old = fs::symlink_metadata(dir.join(".git")).ok().filter(|g| g.is_dir()).map(|g| g.ino().to_string());
    project_id(dir).as_deref() == Some(id) || old.as_deref() == Some(id)
}

pub fn worktree_gone(dir: &Path, main: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    if !main.is_absolute() || !main.is_dir() {
        return false;
    }
    let mut up = dir.parent().map(Path::to_path_buf).unwrap_or_default();
    while !up.exists() {
        match up.parent() {
            Some(p) => up = p.to_path_buf(),
            None => return false,
        }
    }
    if fs::metadata(&up).map_or(true, |m| m.permissions().mode() & 0o111 == 0) {
        return false;
    }
    let Some(list) = run_program::run_ok(
        Spec::new("git")
            .arg("-C")
            .arg(main)
            .args(["worktree", "list", "--porcelain"]),
    ) else {
        return false;
    };
    let want = format!("worktree {}", dir.display());
    let (mut found, mut here, mut prunable) = (false, false, false);
    for line in list.lines() {
        if line == want {
            found = true;
            here = true;
        } else if line.starts_with("worktree ") {
            here = false;
        } else if here && line.starts_with("prunable") {
            prunable = true;
        }
    }
    !found || prunable
}

pub fn common_dir(dir: &Path) -> Option<PathBuf> {
    let dot = dir.join(".git");
    if is_dir_not_link(&dot) {
        return Some(dot);
    }
    if !dot.is_file() {
        return None;
    }
    let out = run_program::run_ok(
        Spec::new("git")
            .arg("-C")
            .arg(dir)
            .args(["rev-parse", "--git-common-dir"]),
    )?;
    Some(dir.join(out.trim()))
}

pub fn worktree_paths(dir: &Path) -> Vec<PathBuf> {
    let Some(trees) = common_dir(dir).map(|c| c.join("worktrees")) else {
        return Vec::new();
    };
    if !trees.is_dir() || is_empty_dir(&trees) {
        return Vec::new();
    }
    let Some(out) = run_program::run_ok(Spec::new("git").arg("-C").arg(dir).args([
        "worktree",
        "list",
        "--porcelain",
    ])) else {
        return Vec::new();
    };
    let main = fs::canonicalize(dir).ok();
    let mut paths: Vec<PathBuf> = out
        .split("\n\n")
        .filter(|block| {
            !block
                .lines()
                .any(|l| l == "bare" || l.starts_with("prunable"))
        })
        .filter_map(|block| block.lines().find_map(|l| l.strip_prefix("worktree ")))
        .filter_map(|path| fs::canonicalize(path).ok())
        .filter(|path| Some(path) != main.as_ref() && path.is_dir())
        .filter(|path| whystack_stack::repo::main_clone(path).is_some())
        .collect();
    paths.sort();
    paths
}

pub fn worktrees_of(dir: &Path) -> Vec<Value> {
    worktree_paths(dir)
        .iter()
        .map(|path| {
            json!({
                "name": file_name(path),
                "dir": short(path),
                "git": true,
                "setup": markers(path),
                "worktree": true,
                "main": short(dir),
                "mode": crate::project::mode_of(path),
                "picked": crate::project::picked_mode(path),
            })
        })
        .collect()
}

pub fn worktree_refusal(path: &Path) -> Option<String> {
    let main = whystack_stack::repo::main_clone(path)?;
    Some(format!(
        "{} is a worktree. Add its project {} instead.",
        file_name(path),
        short(&main)
    ))
}
