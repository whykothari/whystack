use crate::files::{SETUP_DIRS, TOP_FILES};
use crate::git_worktrees::worktrees_of;
use whystack_stack::find_stack::short;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

pub fn is_empty_dir(dir: &Path) -> bool {
    fs::read_dir(dir).is_ok_and(|mut entries| entries.next().is_none())
}

pub fn is_dir_not_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
}

pub fn markers(dir: &Path) -> Vec<&'static str> {
    TOP_FILES
        .iter()
        .filter(|f| dir.join(f).is_file())
        .chain(SETUP_DIRS.iter().filter(|d| is_dir_not_link(&dir.join(d))))
        .copied()
        .collect()
}

pub fn subdirs(dir: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| is_dir_not_link(p))
        .filter(|p| whystack_stack::repo::main_clone(p).is_none())
        .filter(|p| {
            !p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with('.'))
        })
        .collect();
    dirs.sort();
    dirs
}

pub fn is_sub_project(project: &Path, dir: &Path) -> bool {
    !project.join(".git").exists() && dir.join(".git").exists()
}

pub fn project_row(dir: &Path, name: String) -> Value {
    json!({
        "name": name,
        "dir": short(dir),
        "git": dir.join(".git").exists(),
        "setup": markers(dir),
        "worktrees": worktrees_of(dir),
    })
}

pub fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

pub fn with_sub_projects(dir: &Path) -> Vec<Value> {
    let mut rows = vec![project_row(dir, file_name(dir))];
    for inner in subdirs(dir).into_iter().filter(|d| is_sub_project(dir, d)) {
        rows.push(project_row(
            &inner,
            format!("{}/{}", file_name(dir), file_name(&inner)),
        ));
    }
    rows
}

pub fn project_node(dir: &Path) -> Value {
    let subs: Vec<Value> = subdirs(dir)
        .into_iter()
        .filter(|d| is_sub_project(dir, d))
        .map(|inner| {
            json!({
                "name": file_name(&inner),
                "dir": short(&inner),
                "worktrees": worktrees_of(&inner),
            })
        })
        .collect();
    json!({
        "name": file_name(dir),
        "dir": short(dir),
        "git": dir.join(".git").exists(),
        "subs": subs,
        "worktrees": worktrees_of(dir),
    })
}
