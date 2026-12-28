use super::new_mode_files::{Files, Lists, names, role_files};
use super::new_servers::{CopyServer, NewServers, new_servers, tool_servers};
use super::{is_plugin_ref, key_list, mode_name_free, tool_plugins, with_list, write_deps};
use crate::Stack;
use crate::find_stack::stack;
use crate::plugins::{market_entry, market_files, plugin_name_free, source_of};
use crate::registry::{SKILLS, copy_mode_skills, mode_path, names_in, on};
use crate::stack_files::{check_name, in_repo, make_dir, no_links, parse, save, stack_lock, text_of};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

const MAX_DESCRIPTION: usize = 120;
pub const SECRETS: &str = "whystack-mcp-registry";

type Written = Vec<(PathBuf, Option<String>)>;

struct Plan {
    name: String,
    role: String,
    files: Files,
    dirs: Vec<PathBuf>,
    secrets: Files,
    deps: bool,
}

pub(super) fn description_of(value: &Value) -> Result<&str, String> {
    let description = text_of(value, "description")?.trim();
    if description.is_empty() || description.contains('\n') {
        return Err("give a description of one line".to_string());
    }
    if description.chars().count() > MAX_DESCRIPTION {
        return Err(format!("keep the description to {MAX_DESCRIPTION} characters"));
    }
    Ok(description)
}

fn picked_lists(stack: &Path, value: &Value, name: &str) -> Result<Lists, String> {
    let inherit = names(value, "inherit")?;
    let tools = tool_plugins()?;
    if let Some(bad) = inherit.iter().find(|t| !tools.contains(t)) {
        return Err(format!("{bad} is not a tool plugin in the marketplace"));
    }
    let plugins = names(value, "plugins")?;
    if let Some(bad) = plugins.iter().find(|p| !is_plugin_ref(p)) {
        return Err(format!("{bad} is not a plugin id; use name@marketplace"));
    }
    let mut skills = vec![name.to_string()];
    for skill in names(value, "skills")? {
        if !stack.join(SKILLS).join(&skill).join("SKILL.md").is_file() {
            return Err(format!("{SKILLS}/ has no skill named {skill}"));
        }
        if !skills.contains(&skill) {
            skills.push(skill);
        }
    }
    Ok(Lists { inherit, skills, plugins })
}

fn plan(value: &Value, copy: CopyServer) -> Result<Plan, String> {
    let name = text_of(value, "name")?.trim();
    check_name(name)?;
    let description = description_of(value)?;
    let stack = stack()?;
    if !on(&stack) {
        return Err(format!("a new mode needs {SKILLS}/ in the stack"));
    }
    mode_name_free(name)?;
    plugin_name_free(name)?;
    let parent = value["parent"].as_str().unwrap_or_default().trim();
    let added = new_servers(&stack, value, copy)?;
    let mut lists = picked_lists(&stack, value, name)?;
    crate::registry::add_names(&mut lists.inherit, added.names.clone());
    let role = if parent.is_empty() {
        if stack.join(SKILLS).join(name).exists() {
            return Err(format!("{SKILLS}/ already has a skill named {name}"));
        }
        name
    } else {
        check_name(parent)?;
        if parent == "core" {
            return Err("core is the base of every mode, so it has no sub-roles".to_string());
        }
        let text =
            fs::read_to_string(stack.join(mode_path(parent, parent))).map_err(|_| format!("no role named {parent}"))?;
        let union = |key: &str, picked: Vec<String>| {
            let mut out = names_in(&text, key);
            crate::registry::add_names(&mut out, picked);
            out
        };
        lists.inherit = union("inherit", lists.inherit);
        lists.skills = union("skills", lists.skills);
        parent
    };
    let mut dirs = added.dirs(&stack);
    dirs.extend([
        stack.join("roles").join(role).join(name),
        stack.join("roles").join(role),
        stack.join(SKILLS).join(name),
    ]);
    dirs.retain(|d| !d.exists());
    let mut files = role_files(&stack, role, name, description, &lists);
    files.extend(added.files);
    let mut entries = added.entries;
    entries.push(market_entry(name, &source_of("roles", &format!("{role}/{name}")), description, false));
    files.extend(market_files(&stack, &entries)?);
    Ok(Plan {
        name: name.to_string(),
        role: role.to_string(),
        files,
        dirs,
        secrets: added.secrets,
        deps: !lists.inherit.is_empty(),
    })
}

fn role_server_plan(stack: &Path, value: &Value, copy: CopyServer) -> Result<(Files, NewServers), String> {
    let role = text_of(value, "role")?;
    check_name(role)?;
    let mode = value["mode"].as_str().unwrap_or(role);
    check_name(mode)?;
    let added = new_servers(stack, value, copy)?;
    if added.names.is_empty() {
        return Err("there is no new server to add".to_string());
    }
    let path = mode_path(role, mode);
    let text = fs::read_to_string(stack.join(&path)).map_err(|e| format!("cannot read {path}: {e}"))?;
    let (mut list, _) = key_list(&text, "inherit")?;
    crate::registry::add_names(&mut list, added.names.clone());
    let mut files = added.files.clone();
    files.extend(market_files(stack, &added.entries)?);
    files.push((path, with_list(&text, "inherit", &list)?));
    Ok((files, added))
}

fn write_files(stack: &Path, files: &Files) -> (Written, Result<(), String>) {
    let mut written = Vec::new();
    for (path, text) in files {
        let full = stack.join(path);
        let old = fs::read_to_string(&full).ok();
        let step = full.parent().map_or(Ok(()), make_dir).and_then(|()| save(&full, path, text));
        if let Err(e) = step {
            return (written, Err(e));
        }
        written.push((full, old));
    }
    (written, Ok(()))
}

fn undo(written: Written, dirs: &[PathBuf]) -> Vec<String> {
    let mut left = Vec::new();
    for (full, old) in written.into_iter().rev() {
        let back = match old {
            Some(text) => whystack_base::safe_write::write(&full, text, None),
            None => fs::remove_file(&full),
        };
        if back.is_err() {
            left.push(in_repo(&full));
        }
    }
    for dir in dirs {
        if dir.is_dir() && no_links(dir).is_ok() {
            let _ = fs::remove_dir_all(dir);
        }
    }
    left
}

pub(super) fn write_or_undo(stack: &Path, files: &Files, dirs: &[PathBuf], deps: bool) -> Result<(), String> {
    let (written, mut result) = write_files(stack, files);
    if result.is_ok() && deps {
        result = write_deps(stack).map(|_| ());
    }
    result.map_err(|e| {
        let left = undo(written, dirs);
        if left.is_empty() {
            format!("{e}. The page put the stack back as it was")
        } else {
            format!("{e}. The page could not put back {}", left.join(", "))
        }
    })
}

pub(super) fn dry_files(stack: &Path, files: &Files) -> Vec<Value> {
    files
        .iter()
        .map(|(path, text)| {
            let before = fs::read_to_string(stack.join(path)).ok();
            json!({ "path": path, "new": before.is_none(), "before": before.unwrap_or_default(), "after": text })
        })
        .collect()
}

pub(super) fn keep_secrets(secrets: &Files) -> Vec<String> {
    secrets
        .iter()
        .filter_map(|(account, secret)| {
            let why = whystack_base::secret_store::set(SECRETS, account, secret).err()?;
            Some(format!("cannot keep the secret {account}: {why}"))
        })
        .collect()
}

pub fn role_servers_json(body: &str, copy: CopyServer) -> Result<String, String> {
    let value = parse(body)?;
    let lock = stack_lock()?;
    let stack = stack()?;
    let (files, added) = role_server_plan(&stack, &value, copy)?;
    write_or_undo(&stack, &files, &added.dirs(&stack), true)?;
    drop(lock);
    let warnings = keep_secrets(&added.secrets);
    Ok(json!({ "ok": true, "names": added.names, "warnings": warnings }).to_string())
}

pub fn tool_servers_json(body: &str, copy: CopyServer) -> Result<String, String> {
    let value = parse(body)?;
    let lock = stack_lock()?;
    let stack = stack()?;
    let (files, secrets) = tool_servers(&stack, &value, copy)?;
    write_or_undo(&stack, &files, &[], false)?;
    drop(lock);
    Ok(json!({ "ok": true, "warnings": keep_secrets(&secrets) }).to_string())
}

pub fn mode_json(body: &str, copy: CopyServer) -> Result<String, String> {
    let value = parse(body)?;
    let lock = stack_lock()?;
    let plan = plan(&value, copy)?;
    let stack = stack()?;
    if value["dry"] == true {
        return Ok(json!({ "files": dry_files(&stack, &plan.files), "role": plan.role }).to_string());
    }
    write_or_undo(&stack, &plan.files, &plan.dirs, plan.deps)?;
    let mut warnings = Vec::new();
    if let Err(e) = Stack::load(&stack).and_then(|s| copy_mode_skills(&s, &plan.name)) {
        warnings.push(format!("whystack refresh {} failed: {e}", plan.name));
    }
    drop(lock);
    warnings.extend(keep_secrets(&plan.secrets));
    Ok(json!({ "ok": true, "mode": plan.name, "role": plan.role, "warnings": warnings }).to_string())
}

#[cfg(test)]
mod tests;
