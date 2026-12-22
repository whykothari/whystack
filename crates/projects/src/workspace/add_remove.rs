use super::*;

pub fn add_json(body: &str) -> Result<String, String> {
    add_to(WORKSPACES, body)
}

pub fn remove_json(body: &str) -> Result<String, String> {
    remove_from(WORKSPACES, body)
}

pub fn holds_projects(dir: &Path) -> bool {
    !dir.join(".git").exists() && subdirs(dir).iter().any(|d| d.join(".git").exists() || !markers(d).is_empty())
}

pub fn add_folder_json(body: &str) -> Result<String, String> {
    let path = path_of(body)?;
    let path = fs::canonicalize(&path).map_err(|_| format!("{} is not a folder", short(&path)))?;
    let (workspaces, projects) = (saved()?, added()?);
    let known = workspaces.contains(&path) || is_listed(&path, &workspaces, &projects);
    let workspace = holds_projects(&path);
    if !known {
        add_to(if workspace { WORKSPACES } else { ADDED }, &json!({ "path": path }).to_string())?;
    }
    let projects = if workspace { projects_in(&path).len() } else { 1 };
    Ok(json!({ "path": short(&path), "known": known, "workspace": workspace, "projects": projects }).to_string())
}

pub fn remove_project_json(body: &str) -> Result<String, String> {
    remove_from(ADDED, body)
}

pub fn add_to(name: &str, body: &str) -> Result<String, String> {
    let path = path_of(body)?;
    let _lock = list_lock();
    if !path.is_dir() {
        return Err(format!("{} is not a folder", short(&path)));
    }
    let path = fs::canonicalize(&path).map_err(|e| e.to_string())?;
    if name == ADDED
        && let Some(refusal) = worktree_refusal(&path)
    {
        return Err(refusal);
    }
    let home_real = home().and_then(|h| fs::canonicalize(h).ok());
    if name == ADDED && home_real.as_ref().is_some_and(|h| h.starts_with(&path)) {
        return Err("pick a project folder, not your home folder or a folder above it".to_string());
    }
    if name == WORKSPACES && home_real.as_ref() == Some(&path) {
        return Err("pick a folder that holds projects, not your home folder".to_string());
    }
    let (mut list, kept) = parse(&list_text(name)?);
    if !list.contains(&path) {
        list.push(path);
        store(name, &list, &kept)?;
    }
    workspaces_json()
}

pub fn remove_from(name: &str, body: &str) -> Result<String, String> {
    let path = path_of(body)?;
    let _lock = list_lock();
    let (mut list, kept) = parse(&list_text(name)?);
    drop_folder(&mut list, &path);
    store(name, &list, &kept)?;
    workspaces_json()
}

pub fn drop_folder(list: &mut Vec<PathBuf>, path: &Path) {
    let real = fs::canonicalize(path).ok();
    list.retain(|p| p != path && (real.is_none() || fs::canonicalize(p).ok() != real));
}

pub fn allowed(dir: &str) -> Result<PathBuf, String> {
    project_dir(dir).or_else(|_| workspace_project(dir))
}

pub fn workspace_project(dir: &str) -> Result<PathBuf, String> {
    let full = fs::canonicalize(expand(dir)?).map_err(|_| format!("{dir} is not on this computer"))?;
    let real = |list: Vec<PathBuf>| -> Vec<PathBuf> { list.iter().filter_map(|p| fs::canonicalize(p).ok()).collect() };
    if is_listed(&full, &real(saved().unwrap_or_default()), &real(added()?)) {
        Ok(full)
    } else {
        Err(format!("{dir} is not a listed project"))
    }
}

pub fn is_listed(dir: &Path, workspaces: &[PathBuf], projects: &[PathBuf]) -> bool {
    let is_project =
        |d: &Path| workspaces.iter().any(|w| d.parent() == Some(w.as_path())) || projects.iter().any(|p| p == d);
    let listed = |d: &Path| is_project(d) || d.parent().is_some_and(|p| is_project(p) && is_sub_project(p, d));
    match whystack_stack::repo::main_clone(dir) {
        Some(main) => listed(&main) && worktree_paths(&main).iter().any(|w| w == dir),
        None => listed(dir),
    }
}
