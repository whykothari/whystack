use super::*;

pub fn writable(path: &str) -> Result<(), String> {
    let parts: Vec<&str> = path.split('/').collect();
    let safe = |part: &&str| {
        !part.is_empty()
            && *part != "."
            && *part != ".."
            && part.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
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
            || (SETUP_DIRS.iter().any(|d| path.starts_with(&format!("{d}/")))
                && whystack_stack::stack_files::TEXT_TYPES.contains(&kind)));
    if ok {
        Ok(())
    } else {
        Err(format!(
            "{path} is not an agent setup file that the page can change. Use a top file such as AGENTS.md, or a text file in .claude, .codex, .agents, or another setup folder."
        ))
    }
}

pub fn no_links_between(root: &Path, full: &Path) -> Result<(), String> {
    let rel = full.strip_prefix(root).map_err(|_| "the file is not in the project".to_string())?;
    let mut at = root.to_path_buf();
    for part in rel.parent().into_iter().flat_map(Path::components) {
        at.push(part);
        if fs::symlink_metadata(&at).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err(format!("{} is a link, so the page does not write through it", short(&at)));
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
        Err("a folder on its path is a link that leaves the project, so the page does not read it".into())
    }
}

pub fn git_ignored(root: &Path, path: &str) -> bool {
    run_program::run(Spec::new("git").arg("-C").arg(root).args(["check-ignore", "-q", "--", path]))
        .is_ok_and(|out| out.ok)
}

pub fn tracked(root: &Path, path: &str) -> bool {
    run_program::run(Spec::new("git").arg("-C").arg(root).args(["ls-files", "--error-unmatch", "--", path]))
        .is_ok_and(|out| out.ok)
}

pub fn file_json(dir: &str, path: &str) -> Result<String, String> {
    read_file(&allowed(dir)?, path).map(|file| file.to_string())
}

pub fn read_file(root: &Path, path: &str) -> Result<Value, String> {
    let listed = shown_files(root);
    if !listed.iter().any(|p| p == path) {
        return Err(format!("{path} is not an agent setup file of this project"));
    }
    let name = path.rsplit('/').next().unwrap_or(path);
    if looks_secret(name) {
        return Err(format!("{path} can hold a secret, so the page does not read it"));
    }
    let full = root.join(path);
    inside(root, &full).map_err(|e| format!("{path}: {e}"))?;
    let link = fs::read_link(&full).ok();
    let mut file = json!({
        "path": path,
        "link": link,
        "tracked": tracked(root, path),
        "editable": link.is_none() && writable(path).is_ok() && no_links_between(root, &full).is_ok(),
        "deletable": link.is_none() && path.split('/').count() <= MAX_PARTS,
    });
    let real_root = fs::canonicalize(root).map_err(|e| e.to_string())?;
    let real = fs::canonicalize(&full).unwrap_or_default();
    let target_listed = real.strip_prefix(&real_root).is_ok_and(|rel| listed.iter().any(|p| rel == Path::new(p)));
    if link.is_some() && !target_listed {
        return Ok(file);
    }
    if fs::metadata(&real).map_err(|e| e.to_string())?.len() > MAX_TEXT {
        file["note"] = json!("This file is too large to show.");
        return Ok(file);
    }
    let bytes = fs::read(&real).map_err(|e| format!("cannot read {path}: {e}"))?;
    match String::from_utf8(bytes) {
        Ok(text) => file["text"] = json!(text),
        Err(_) => file["note"] = json!("This file is binary."),
    }
    Ok(file)
}
