use super::*;

pub fn workspace_groups(saved: &[PathBuf], hidden: &[PathBuf]) -> Vec<Value> {
    saved
        .iter()
        .map(|w| {
            json!({
                "path": short(w),
                "exists": w.is_dir(),
                "projects": projects_in(w, hidden),
            })
        })
        .collect()
}

pub fn workspaces_json() -> Result<String, String> {
    let list = workspace_groups(&saved()?, &hidden()?);
    let projects: Vec<Value> = added()?
        .iter()
        .map(|p| {
            json!({
                "path": short(p),
                "exists": p.is_dir(),
                "projects": if p.is_dir() { with_sub_projects(p) } else { Vec::new() },
            })
        })
        .collect();
    Ok(json!({ "workspaces": list, "added": projects, "picker": cfg!(target_os = "macos") }).to_string())
}

pub fn projects_in(workspace: &Path, hidden: &[PathBuf]) -> Vec<Value> {
    let is_hidden = |node: &Value| node["dir"].as_str().is_some_and(|dir| hidden.iter().any(|h| short(h) == dir));
    subdirs(workspace).iter().flat_map(|dir| with_sub_projects(dir)).filter(|node| !is_hidden(node)).collect()
}

pub fn preview_json(body: &str) -> Result<String, String> {
    let path = path_of(body)?;
    let shown = short(&path);
    let folder = fs::canonicalize(&path)
        .ok()
        .filter(|p| p.is_dir())
        .ok_or_else(|| format!("{shown} is not a folder on this computer"))?;
    Ok(folder_tree(&folder).to_string())
}

pub fn pick_json() -> Result<String, String> {
    match pick_folder()? {
        Some(path) => preview_json(&json!({ "path": path }).to_string()),
        None => Ok(json!({ "cancelled": true }).to_string()),
    }
}

pub fn folder_tree(folder: &Path) -> Value {
    json!({
        "path": short(folder),
        "projects": subdirs(folder).iter().map(|d| project_node(d)).collect::<Vec<Value>>(),
    })
}
