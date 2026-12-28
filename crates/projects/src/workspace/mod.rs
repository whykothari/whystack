mod add_remove;
mod page_lists;

pub use add_remove::*;
pub use page_lists::*;

use crate::git_worktrees::{worktree_paths, worktree_refusal};
use crate::project::{canon, is_sub_project, markers, project_dir, project_node, subdirs, with_sub_projects};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use whystack_stack::find_stack::{home, short};

pub const WORKSPACES: &str = "workspaces";

pub const ADDED: &str = "projects";

pub const HIDDEN: &str = "hidden-projects";

pub fn list_file(name: &str) -> Result<PathBuf, String> {
    if whystack_stack::find_stack::in_home() {
        return Ok(whystack_base::whystack_folders::state_dir()?.join(name));
    }
    Ok(home().ok_or("cannot find your home folder")?.join(".config/whystack").join(name))
}

pub fn expand(path: &str) -> Result<PathBuf, String> {
    let path = path.trim();
    let full = whystack_stack::find_stack::expand(path).ok_or("cannot find your home folder")?;
    if !full.is_absolute() {
        return Err(format!("{path} is not a full path; start it with / or ~"));
    }
    Ok(full)
}

pub fn list_text(name: &str) -> Result<String, String> {
    match fs::read_to_string(list_file(name)?) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(format!("cannot read the list of {name}: {e}")),
    }
}

pub fn parse(text: &str) -> (Vec<PathBuf>, Vec<String>) {
    let (mut list, mut kept) = (Vec::new(), Vec::new());
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        match expand(line) {
            Ok(path) => list.push(path),
            Err(_) => kept.push(line.to_string()),
        }
    }
    (list, kept)
}

pub fn saved() -> Result<Vec<PathBuf>, String> {
    Ok(parse(&list_text(WORKSPACES)?).0)
}

pub fn added() -> Result<Vec<PathBuf>, String> {
    Ok(parse(&list_text(ADDED)?).0)
}

pub fn hidden() -> Result<Vec<PathBuf>, String> {
    Ok(parse(&list_text(HIDDEN)?).0)
}

pub fn real_paths(name: &str) -> Vec<PathBuf> {
    parse(&list_text(name).unwrap_or_default()).0.iter().filter_map(|p| canon(p)).collect()
}

pub fn joined(list: &[PathBuf], kept: &[String]) -> String {
    list.iter().map(|p| short(p)).chain(kept.iter().cloned()).map(|l| format!("{l}\n")).collect()
}

pub fn store(name: &str, list: &[PathBuf], kept: &[String]) -> Result<(), String> {
    write_list(name, &joined(list, kept))
}

pub fn write_list(name: &str, text: &str) -> Result<(), String> {
    let file = list_file(name)?;
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("cannot make {}: {e}", dir.display()))?;
    }
    whystack_base::safe_write::write(&file, text, None).map_err(|e| format!("cannot write {}: {e}", file.display()))
}

pub static LIST: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub fn list_lock() -> std::sync::MutexGuard<'static, ()> {
    LIST.lock().unwrap_or_else(|p| p.into_inner())
}

pub fn path_of(body: &str) -> Result<PathBuf, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    expand(value["path"].as_str().ok_or("path is missing")?)
}

#[cfg(test)]
mod tests;
