use super::*;

pub fn writable(path: &str) -> Result<(), String> {
    let parts: Vec<&str> = path.split('/').collect();
    let safe = |part: &&str| {
        !part.is_empty()
            && *part != "."
            && *part != ".."
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
    };
    let name = parts.last().copied().unwrap_or_default();
    let kind = name.rsplit_once('.').map(|(_, k)| k).unwrap_or("");
    let ok = parts.iter().all(safe)
        && parts.len() <= MAX_PARTS
        && !parts.iter().any(|p| SKIP.contains(p))
        && !looks_secret(name)
        && name != ".DS_Store"
        && (TOP_FILES.contains(&path)
            || (NESTED.contains(&name) && !hidden_nested(path))
            || (SETUP_DIRS
                .iter()
                .any(|d| path.starts_with(&format!("{d}/")))
                && crate::edit::TEXT_TYPES.contains(&kind)));
    if ok {
        Ok(())
    } else {
        Err(format!(
            "{path} is not an agent setup file that the page can change. Use a top file such as AGENTS.md, or a text file in .claude, .codex, .agents, or another setup folder."
        ))
    }
}

pub fn no_links_between(root: &Path, full: &Path) -> Result<(), String> {
    let rel = full
        .strip_prefix(root)
        .map_err(|_| "the file is not in the project".to_string())?;
    let mut at = root.to_path_buf();
    for part in rel.parent().into_iter().flat_map(Path::components) {
        at.push(part);
        if fs::symlink_metadata(&at).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err(format!(
                "{} is a link, so the page does not write through it",
                short(&at)
            ));
        }
    }
    Ok(())
}

pub fn inside(root: &Path, full: &Path) -> Result<(), String> {
    let real_root = fs::canonicalize(root).map_err(|e| e.to_string())?;
    let parent = full.parent().ok_or("the file has no folder")?;
    let real = fs::canonicalize(parent).map_err(|e| e.to_string())?;
    if real.starts_with(&real_root) {
        Ok(())
    } else {
        Err(
            "a folder on its path is a link that leaves the project, so the page does not read it"
                .into(),
        )
    }
}

pub fn write_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let dir = value["dir"].as_str().ok_or("dir is missing")?;
    let path = value["path"].as_str().ok_or("path is missing")?.trim();
    let text = value["text"].as_str().ok_or("text is missing")?;
    let new = value["new"].as_bool().unwrap_or(false);
    let root = allowed(dir)?;
    writable(path)?;
    if text.len() > crate::edit::MAX_FILE {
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
    let listed_by_git = path.contains('/')
        && NESTED.contains(&name)
        && !SETUP_DIRS
            .iter()
            .any(|d| path.starts_with(&format!("{d}/")));
    if new && listed_by_git && git_ignored(&root, path) {
        return Err(format!(
            "{path} is in a folder that git ignores, so the list cannot show it. Make it in a folder that git keeps."
        ));
    }
    crate::edit::check_syntax(path, text)?;
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("cannot make the folder of {path}: {e}"))?;
    }
    crate::atomic::write(&full, text, None).map_err(|e| format!("cannot write {path}: {e}"))?;
    Ok(json!({ "ok": true, "path": path }).to_string())
}

pub fn git_ignored(root: &Path, path: &str) -> bool {
    std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["check-ignore", "-q", "--", path])
        .status()
        .is_ok_and(|s| s.success())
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
    if meta.is_dir() {
        return Err(format!("{path} is a folder"));
    }
    fs::remove_file(&full).map_err(|e| format!("cannot delete {path}: {e}"))?;
    let mut dir = full.parent();
    while let Some(folder) = dir.filter(|d| *d != root && is_empty_dir(d)) {
        if fs::remove_dir(folder).is_err() {
            break;
        }
        dir = folder.parent();
    }
    Ok(json!({ "ok": true }).to_string())
}

pub fn tracked(root: &Path, path: &str) -> bool {
    std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["ls-files", "--error-unmatch", "--", path])
        .output()
        .is_ok_and(|out| out.status.success())
}

pub fn file_json(dir: &str, path: &str) -> Result<String, String> {
    let root = allowed(dir)?;
    if !setup_files(&root).iter().any(|p| p == path) {
        return Err(format!("{path} is not an agent setup file of this project"));
    }
    let name = path.rsplit('/').next().unwrap_or(path);
    if looks_secret(name) {
        return Err(format!(
            "{path} can hold a secret, so the page does not read it"
        ));
    }
    let full = root.join(path);
    inside(&root, &full).map_err(|e| format!("{path}: {e}"))?;
    let meta = fs::symlink_metadata(&full).map_err(|e| e.to_string())?;
    if meta.file_type().is_symlink() {
        let target = fs::read_link(&full).map_err(|e| e.to_string())?;
        return Ok(json!({ "path": path, "link": target.display().to_string(), "tracked": tracked(&root, path) }).to_string());
    }
    let tracked = tracked(&root, path);
    let editable = writable(path).is_ok() && no_links_between(&root, &full).is_ok();
    if meta.len() > MAX_TEXT {
        return Ok(
            json!({ "path": path, "note": "This file is too large to show.", "tracked": tracked })
                .to_string(),
        );
    }
    let bytes = fs::read(&full).map_err(|e| format!("cannot read {path}: {e}"))?;
    match String::from_utf8(bytes) {
        Ok(text) => Ok(
            json!({ "path": path, "text": text, "tracked": tracked, "editable": editable })
                .to_string(),
        ),
        Err(_) => Ok(
            json!({ "path": path, "note": "This file is binary.", "tracked": tracked }).to_string(),
        ),
    }
}
