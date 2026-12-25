use super::*;

pub fn add_json(body: &str) -> Result<String, String> {
    add_to(WORKSPACES, body)
}

pub fn holds_projects(dir: &Path) -> bool {
    !dir.join(".git").exists() && subdirs(dir).iter().any(|d| d.join(".git").exists() || !markers(d).is_empty())
}

pub fn add_folder_json(body: &str) -> Result<String, String> {
    let path = path_of(body)?;
    let path = fs::canonicalize(&path).map_err(|_| format!("{} is not a folder", short(&path)))?;
    let (workspaces, projects) = (saved()?, added()?);
    let listed = workspaces.contains(&path) || is_listed(&path, &workspaces, &projects);
    let shown_again = {
        let _lock = list_lock();
        show_again(&path)?
    };
    let workspace = holds_projects(&path);
    if !listed {
        add_to(if workspace { WORKSPACES } else { ADDED }, &json!({ "path": path }).to_string())?;
    }
    let projects = if workspace { projects_in(&path, &hidden()?).len() } else { 1 };
    Ok(json!({ "path": short(&path), "known": listed && !shown_again, "workspace": workspace, "projects": projects })
        .to_string())
}

pub fn remove_projects_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let paths = value["paths"].as_array().ok_or("paths is missing")?;
    let paths = paths.iter().map(|p| expand(p.as_str().ok_or("a path is not text")?)).collect::<Result<Vec<_>, _>>()?;
    let _lock = list_lock();
    let (mut workspaces, kept_workspaces) = parse(&list_text(WORKSPACES)?);
    let (mut projects, kept_projects) = parse(&list_text(ADDED)?);
    let (mut hidden, kept_hidden) = parse(&list_text(HIDDEN)?);
    take_off(&paths, &mut workspaces, &mut projects, &mut hidden);
    store(HIDDEN, &hidden, &kept_hidden)?;
    store(ADDED, &projects, &kept_projects)?;
    store(WORKSPACES, &workspaces, &kept_workspaces)?;
    workspaces_json()
}

pub fn take_off(
    paths: &[PathBuf],
    workspaces: &mut Vec<PathBuf>,
    projects: &mut Vec<PathBuf>,
    hidden: &mut Vec<PathBuf>,
) {
    for path in paths {
        drop_folder(projects, path);
        if !hidden.contains(path) {
            hidden.push(path.clone());
        }
    }
    workspaces.retain(|w| !paths.iter().any(|p| p.starts_with(w)) || !projects_in(w, hidden).is_empty());
}

fn show_again(path: &Path) -> Result<bool, String> {
    let (mut hidden, kept) = parse(&list_text(HIDDEN)?);
    let before = hidden.len();
    hidden.retain(|h| !h.starts_with(path));
    let changed = hidden.len() != before;
    if changed {
        store(HIDDEN, &hidden, &kept)?;
    }
    Ok(changed)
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
    show_again(&path)?;
    let (mut list, kept) = parse(&list_text(name)?);
    if !list.contains(&path) {
        list.push(path);
        store(name, &list, &kept)?;
    }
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
