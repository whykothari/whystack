use super::*;
use staged_files::{Edit, outcome_result, run_edit};
use std::collections::BTreeSet;
use whystack_projects::files::{NESTED, SETUP_DIRS, git_ignored, no_links_between, setup_files, writable};
use whystack_projects::workspace::allowed;
use whystack_providers::agents::connected_agents;
use whystack_stack::repo::walk;

pub fn write_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let dir = value["dir"].as_str().ok_or("dir is missing")?;
    let path = value["path"].as_str().ok_or("path is missing")?.trim();
    let text = value["text"].as_str().ok_or("text is missing")?;
    let new = value["new"].as_bool().unwrap_or(false);
    let root = allowed(dir)?;
    writable(path)?;
    if text.len() > whystack_stack::stack_files::MAX_FILE {
        return Err("the text is too large".to_string());
    }
    let full = root.join(path);
    no_links_between(&root, &full)?;
    match fs::symlink_metadata(&full) {
        Ok(_) if new => return Err(format!("{path} exists already; open it in the list")),
        Ok(meta) if meta.file_type().is_symlink() => {
            return Err(format!("{path} is a link, so the page does not change it"));
        }
        Ok(meta) if meta.is_dir() => return Err(format!("{path} is a folder")),
        Err(_) if !new => return Err(format!("{path} does not exist")),
        _ => {}
    }
    let name = path.rsplit('/').next().unwrap_or_default();
    let listed_by_git =
        path.contains('/') && NESTED.contains(&name) && !SETUP_DIRS.iter().any(|d| path.starts_with(&format!("{d}/")));
    if new && listed_by_git && git_ignored(&root, path) {
        return Err(format!(
            "{path} is in a folder that git ignores, so the list cannot show it. Make it in a folder that git keeps."
        ));
    }
    whystack_stack::stack_files::check_syntax(path, text)?;
    let verb = if new { "made" } else { "changed" };
    let edit = Edit::project(HISTORY, &root, &format!("{verb} {path} on the page"));
    save(edit.write(&full, text, 0o644))?;
    Ok(json!({ "ok": true, "path": path }).to_string())
}

pub fn delete_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let dir = value["dir"].as_str().ok_or("dir is missing")?;
    let path = value["path"].as_str().ok_or("path is missing")?;
    let root = allowed(dir)?;
    if !setup_files(&root).iter().any(|p| p == path) {
        return Err(format!("{path} is not an agent setup file of this project"));
    }
    let full = root.join(path);
    no_links_between(&root, &full)?;
    let meta = fs::symlink_metadata(&full).map_err(|e| e.to_string())?;
    if meta.file_type().is_symlink() {
        return Err(format!("{path} is a link, so the page does not delete it"));
    }
    if meta.is_dir() {
        return Err(format!("{path} is a folder"));
    }
    let edit = Edit::project(HISTORY, &root, &format!("deleted {path} on the page"));
    save(edit.remove(&full, &root))?;
    Ok(json!({ "ok": true }).to_string())
}

pub fn skill_files(root: &Path, folder: &Path) -> Result<Vec<PathBuf>, String> {
    let name = folder.file_name().ok_or("path is missing")?;
    if !folder.starts_with(root) || folder.parent().and_then(Path::file_name) != Some("skills".as_ref()) {
        return Err("the skill is not in this project".into());
    }
    no_links_between(root, &folder.join("SKILL.md"))?;
    if !folder.join("SKILL.md").is_file() {
        return Err("this folder has no SKILL.md".into());
    }
    let link = SETUP_DIRS.iter().map(|d| root.join(d).join("skills").join(name)).find(|at| {
        fs::symlink_metadata(at).is_ok_and(|m| m.file_type().is_symlink())
            && at.canonicalize().is_ok_and(|to| to == folder)
    });
    if let Some(link) = link {
        return Err(format!("{} links to this skill, so the page does not delete it", link.display()));
    }
    let mut names = Vec::new();
    walk(folder, folder, &mut names);
    let files: Vec<PathBuf> = names.iter().filter(|n| !n.ends_with(".DS_Store")).map(|n| folder.join(n)).collect();
    match files.iter().find(|f| fs::read_to_string(f).is_err()) {
        Some(file) => {
            Err(format!("{} is not text, so undo cannot bring it back. Delete the folder yourself", file.display()))
        }
        None => Ok(files),
    }
}

pub fn equal_copies(root: &Path, folder: &Path) -> Vec<PathBuf> {
    let text = |dir: &Path| fs::read(dir.join("SKILL.md")).ok();
    let mine = text(folder);
    let name = folder.file_name().unwrap_or_default();
    let others = SETUP_DIRS.iter().map(|d| root.join(d).join("skills").join(name)).filter(|other| {
        other != folder && mine.is_some() && text(other) == mine && other.canonicalize().is_ok_and(|to| to == *other)
    });
    std::iter::once(folder.to_path_buf()).chain(others).collect()
}

pub fn delete_skill_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let root = allowed(value["dir"].as_str().ok_or("dir is missing")?)?.canonicalize().map_err(|e| e.to_string())?;
    let folder = Path::new(value["path"].as_str().ok_or("path is missing")?);
    let note = format!("deleted the skill {} on the page", folder.file_name().unwrap_or_default().to_string_lossy());
    let mut edit = Edit::project(HISTORY, &root, &note);
    for folder in equal_copies(&root, folder) {
        for file in skill_files(&root, &folder)? {
            edit = edit.remove(&file, folder.parent().unwrap_or(&root));
        }
    }
    save(edit)?;
    Ok(json!({ "ok": true }).to_string())
}

pub fn copy_skill(root: &Path, source: &Path, folders: &[&str]) -> Result<Edit, String> {
    use std::os::unix::fs::PermissionsExt;
    let name = source.file_name().ok_or("name is missing")?.to_string_lossy().into_owned();
    let mut files = Vec::new();
    walk(source, source, &mut files);
    let mut edit = Edit::project(HISTORY, root, &format!("added the skill {name} on the page"));
    let mut made = BTreeSet::new();
    for folder in folders {
        let skills = root.join(folder).join("skills");
        let skills = skills.canonicalize().unwrap_or(skills);
        if !skills.starts_with(root) {
            return Err(format!("{folder}/skills links to a folder outside this project"));
        }
        let to = skills.join(&name);
        if !made.insert(to.clone()) {
            continue;
        }
        if fs::symlink_metadata(&to).is_ok() {
            return Err(format!("{folder}/skills/{name} exists already"));
        }
        for file in files.iter().filter(|f| !f.ends_with(".DS_Store")) {
            let from = source.join(file);
            let text =
                fs::read_to_string(&from).map_err(|_| format!("{file} is not text, so the page cannot copy it"))?;
            let mode = fs::metadata(&from).map_err(|e| e.to_string())?.permissions().mode() & 0o777;
            edit = edit.write(&to.join(file), &text, mode);
        }
    }
    Ok(edit)
}

pub fn add_skill_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let root = allowed(value["dir"].as_str().ok_or("dir is missing")?)?.canonicalize().map_err(|e| e.to_string())?;
    let name = value["name"].as_str().ok_or("name is missing")?;
    whystack_stack::stack_files::check_name(name)?;
    let source = whystack_stack::find_stack::stack()?.join(whystack_stack::registry::SKILLS).join(name);
    if !source.join("SKILL.md").is_file() {
        return Err(format!("whystack has no skill named {name}"));
    }
    let folders: Vec<_> = super::adapters::all()
        .iter()
        .filter(|agent| connected_agents::usable(agent.id()))
        .filter_map(|agent| agent.skill_folder())
        .collect();
    if folders.is_empty() {
        return Err("connect an agent first".into());
    }
    save(copy_skill(&root, &source, &folders)?)?;
    Ok(json!({ "ok": true }).to_string())
}

pub struct ProjectEdit(pub Edit);

impl Job for ProjectEdit {
    type State = ModeState;

    fn kind(&self) -> &'static str {
        "edit"
    }

    fn history(&self) -> &'static str {
        HISTORY
    }

    fn run(&self, ctx: &mut Ctx, _applying: bool) -> Result<(bool, Vec<String>), String> {
        run_edit(ctx, &self.0).map(|_| (true, Vec::new()))
    }
}

fn save(edit: Edit) -> Result<(), String> {
    outcome_result(apply(&ProjectEdit(edit), None))
}

pub fn rename_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let root = allowed(value["dir"].as_str().ok_or("dir is missing")?)?;
    outcome_result(apply(&RenameInstructions(root), None))?;
    Ok(json!({"ok":true}).to_string())
}

pub(super) struct RenameInstructions(pub PathBuf);

impl Job for RenameInstructions {
    type State = ModeState;

    fn kind(&self) -> &'static str {
        "edit"
    }

    fn history(&self) -> &'static str {
        HISTORY
    }

    fn run(&self, ctx: &mut Ctx, _applying: bool) -> Result<(bool, Vec<String>), String> {
        use std::os::unix::fs::PermissionsExt;
        let (old, new) = adapters::INSTRUCTIONS;
        let src = self.0.join(old);
        let dst = self.0.join(new);
        for path in [&src, &dst] {
            no_links_between(&self.0, path)?;
        }
        let meta = fs::symlink_metadata(&src).map_err(|e| format!("{old}: {e}"))?;
        if !meta.is_file() {
            return Err(format!("{old} must be a regular file"));
        }
        if !adapters::absent(&dst) || ctx.view.read(&dst)?.is_some() {
            return Err(format!("cannot rename {old} because {new} already exists or is inaccessible"));
        }
        let text = ctx.view.read(&src)?.ok_or_else(|| format!("cannot read {old}"))?;
        let edit = Edit::project(HISTORY, &self.0, &format!("renamed {old} to {new} on the page"))
            .write(&dst, &text, meta.permissions().mode() & 0o777)
            .remove(&src, &self.0);
        run_edit(ctx, &edit)?;
        Ok((true, Vec::new()))
    }
}
