use super::*;
use whystack_projects::project::Project;
use whystack_stack::repo;

pub fn projects() -> Result<Vec<Project>, String> {
    let db = whystack_base::database::open()?;
    let mut list: Vec<Project> = project_modes::all(&db)?
        .into_iter()
        .filter_map(|row| {
            let role = row.name.clone()?;
            let worktree = row.worktree.clone().or_else(|| repo::main_clone(&row.dir));
            Some(Project { dir: row.dir, role, worktree })
        })
        .collect();
    list.sort_by(|a, b| a.dir.cmp(&b.dir));
    Ok(list)
}

pub fn projects_json() -> Result<String, String> {
    let db = whystack_base::database::open()?;
    let mut rows: Vec<ProjectMode> = project_modes::all(&db)?.into_iter().filter(ProjectMode::has_mode).collect();
    rows.sort_by(|a, b| a.dir.cmp(&b.dir));
    let list: Vec<Value> = rows
        .iter()
        .map(|row| {
            let mut entry = json!({
                "dir": short(&row.dir),
                "name": row.dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                "exists": row.dir.is_dir(),
                "role": row.name,
                "picked": project::picked_mode(&row.dir),
                "worktree": row.worktree.clone().or_else(|| repo::main_clone(&row.dir)).as_deref().map(short),
            });
            for adapter in adapters::all() {
                for (key, value) in adapter.page_fields(row) {
                    entry[key] = value;
                }
            }
            entry
        })
        .collect();
    let stack = whystack_stack::find_stack::stack()?;
    Ok(json!({ "projects": list, "roles": whystack_stack::roles::mode_names(&stack)? }).to_string())
}
