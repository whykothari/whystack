use super::*;
use staged_files::{Edit, outcome_result, run_edit};
use whystack_projects::files::{NESTED, SETUP_DIRS, git_ignored, no_links_between, setup_files, writable};
use whystack_projects::workspace::allowed;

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
