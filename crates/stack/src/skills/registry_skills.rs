use crate::find_stack::stack;
use crate::registry::{SKILLS, config_files, listed, mode_path, on};
use crate::roles::remove_from_list;
use crate::stack_files::{in_repo, owner_dir};
use std::fs;
use std::path::PathBuf;

pub fn skill_folder(owner: &str, name: &str) -> Result<PathBuf, String> {
    let stack = stack()?;
    if owner == SKILLS {
        return if on(&stack) { Ok(stack.join(SKILLS).join(name)) } else { Err(format!("the stack has no {SKILLS}/")) };
    }
    let dir = owner_dir(owner)?;
    if owner.starts_with("roles/") && on(&stack) {
        Ok(stack.join(SKILLS).join(name))
    } else {
        Ok(dir.join("skills").join(name))
    }
}

pub fn own_config(owner: &str) -> Option<(String, PathBuf)> {
    let role = owner.strip_prefix("roles/")?;
    let stack = stack().ok()?;
    on(&stack).then(|| {
        let path = mode_path(role, role);
        (path.clone(), stack.join(path))
    })
}

pub fn drop_from_modes(owner: &str, name: &str) -> Result<bool, String> {
    let stack = stack()?;
    if !on(&stack) || (owner != SKILLS && !owner.starts_with("roles/")) {
        return Ok(false);
    }
    let roles: Vec<String> = fs::read_dir(stack.join("roles"))
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|r| r.file_name().to_string_lossy().into_owned())
        .collect();
    for role in &roles {
        if owner != SKILLS && owner != format!("roles/{role}") {
            continue;
        }
        for full in config_files(&stack, role) {
            remove_from_list(&full, &in_repo(&full), "skills", name)?;
            let copy = full.with_file_name("skills").join(name);
            if copy.is_dir() {
                fs::remove_dir_all(&copy).map_err(|e| format!("cannot delete {}: {e}", in_repo(&copy)))?;
            }
        }
    }
    Ok(roles.iter().any(|r| listed(&stack, r).iter().any(|n| n == name)))
}
