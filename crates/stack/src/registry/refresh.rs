use super::{SKILLS, mode_listed, on, safe};
use crate::Stack;
use crate::find_stack::stack;
use crate::roles::mode_names;
use crate::stack_files::{check_name, parse, stack_lock, text_of};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

fn tree(dir: &Path) -> Vec<(PathBuf, Option<Vec<u8>>)> {
    let mut out = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(at) = todo.pop() {
        for entry in fs::read_dir(&at).into_iter().flatten().flatten() {
            let path = entry.path();
            let rel = path.strip_prefix(dir).unwrap_or(&path).to_path_buf();
            match entry.file_type() {
                Ok(t) if t.is_dir() => {
                    out.push((rel, None));
                    todo.push(path);
                }
                Ok(t) if t.is_file() => out.push((rel, fs::read(&path).ok())),
                _ => {}
            }
        }
    }
    out.sort();
    out
}

fn copy_tree(from: &Path, to: &Path) -> Result<(), String> {
    fs::create_dir_all(to).map_err(|e| format!("cannot make {}: {e}", to.display()))?;
    for (rel, bytes) in tree(from) {
        let target = to.join(&rel);
        match bytes {
            None => fs::create_dir_all(&target),
            Some(_) => fs::copy(from.join(&rel), &target).map(|_| ()),
        }
        .map_err(|e| format!("cannot write {}: {e}", target.display()))?;
    }
    Ok(())
}

fn no_links(stack: &Stack, path: &Path) -> Result<(), String> {
    let rest = path.strip_prefix(&stack.root).map_err(|_| "the path is not in the stack".to_string())?;
    let mut at = stack.root.clone();
    for part in rest.components() {
        at.push(part);
        if fs::symlink_metadata(&at).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err(format!("{} is a link, so whystack does not change what is in it", stack.short(&at)));
        }
    }
    Ok(())
}

fn mode_config(stack: &Stack, mode: &str) -> Result<PathBuf, String> {
    stack.config_of(mode).ok_or_else(|| format!("no mode named {mode}"))
}

pub fn copy_mode_skills(stack: &Stack, mode: &str) -> Result<(), String> {
    if !on(&stack.root) || mode == "core" {
        return Ok(());
    }
    let config = mode_config(stack, mode)?;
    let dir = config.with_file_name("skills");
    let names = mode_listed(&config, "skills");
    for name in &names {
        if !stack.root.join(SKILLS).join(name).join("SKILL.md").is_file() {
            return Err(format!("mode {mode} lists the skill {name}, which is not in {SKILLS}/"));
        }
    }
    no_links(stack, &dir)?;
    if dir.exists() {
        fs::remove_dir_all(&dir).map_err(|e| format!("cannot write {}: {e}", stack.short(&dir)))?;
    }
    fs::create_dir_all(&dir).map_err(|e| format!("cannot write {}: {e}", stack.short(&dir)))?;
    for name in names {
        copy_tree(&stack.root.join(SKILLS).join(&name), &dir.join(&name))
            .map_err(|e| format!("cannot copy {name} into {}: {e}", stack.short(&dir)))?;
    }
    Ok(())
}

pub fn mode_stale(stack: &Stack, mode: &str) -> bool {
    let Some(config) = stack.config_of(mode) else {
        return false;
    };
    let dir = config.with_file_name("skills");
    let mut want = mode_listed(&config, "skills");
    for name in &want {
        if tree(&stack.root.join(SKILLS).join(name)) != tree(&dir.join(name)) {
            return true;
        }
    }
    let mut have: Vec<String> = fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with('.'))
        .collect();
    want.sort();
    have.sort();
    want != have
}

pub fn stale_modes(stack: &Stack) -> Vec<String> {
    if !on(&stack.root) {
        return Vec::new();
    }
    mode_names(&stack.root).unwrap_or_default().into_iter().filter(|m| m != "core" && mode_stale(stack, m)).collect()
}

pub fn refresh(stack: &Stack, modes: &[String]) -> Result<Vec<String>, String> {
    if !on(&stack.root) {
        return Err(format!("this stack has no {SKILLS}/, so there is nothing to refresh"));
    }
    let modes: Vec<String> = if modes.is_empty() {
        mode_names(&stack.root)?.into_iter().filter(|m| m != "core").collect()
    } else {
        modes.to_vec()
    };
    for mode in &modes {
        if mode == "core" || !safe(mode) || stack.config_of(mode).is_none() {
            return Err(format!("no mode named {mode}"));
        }
    }
    for mode in &modes {
        copy_mode_skills(stack, mode)?;
    }
    Ok(modes)
}

pub fn refresh_status_json() -> Result<String, String> {
    let stack = Stack::load(&stack()?)?;
    Ok(json!({ "stale": stale_modes(&stack) }).to_string())
}

pub fn refresh_json(body: &str) -> Result<String, String> {
    let value = parse(body)?;
    let modes: Vec<String> = match value["modes"].as_array() {
        Some(list) => list.iter().filter_map(Value::as_str).map(str::to_string).collect(),
        None => vec![text_of(&value, "role")?.to_string()],
    };
    if modes.is_empty() {
        return Err("modes is empty".to_string());
    }
    for mode in &modes {
        check_name(mode)?;
    }
    let _lock = stack_lock()?;
    let done = refresh(&Stack::load(&stack()?)?, &modes)?;
    Ok(json!({ "ok": true, "modes": done }).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_the_listed_skills_and_finds_old_copies() {
        let dir = std::env::temp_dir().join(format!("whystack-refresh-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("skills-registry/a/refs")).unwrap();
        fs::write(dir.join("skills-registry/a/SKILL.md"), "A").unwrap();
        fs::write(dir.join("skills-registry/a/refs/x.md"), "X").unwrap();
        fs::write(dir.join("skills-registry/a/run.sh"), "echo").unwrap();
        fs::set_permissions(dir.join("skills-registry/a/run.sh"), std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .unwrap();
        fs::create_dir_all(dir.join("roles/r/r/skills/old")).unwrap();
        fs::write(dir.join("roles/r/r/r.toml"), "skills = [\"a\"]\n").unwrap();
        let stack = Stack::load(&dir).unwrap();
        assert!(mode_stale(&stack, "r"));
        assert_eq!(stale_modes(&stack), ["r"]);
        copy_mode_skills(&stack, "r").unwrap();
        assert_eq!(fs::read_to_string(dir.join("roles/r/r/skills/a/refs/x.md")).unwrap(), "X");
        assert!(!dir.join("roles/r/r/skills/old").exists());
        let mode = std::os::unix::fs::PermissionsExt::mode(
            &fs::metadata(dir.join("roles/r/r/skills/a/run.sh")).unwrap().permissions(),
        );
        assert_eq!(mode & 0o111, 0o111);
        assert!(!mode_stale(&stack, "r"));
        fs::write(dir.join("skills-registry/a/SKILL.md"), "B").unwrap();
        assert!(mode_stale(&stack, "r"));
        fs::write(dir.join("roles/r/r/r.toml"), "skills = [\"gone\"]\n").unwrap();
        assert!(copy_mode_skills(&stack, "r").is_err());
        assert!(refresh(&stack, &["core".to_string()]).is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}
