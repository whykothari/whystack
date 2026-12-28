use super::mode_name_free;
use super::new_mode::{description_of, dry_files, keep_secrets, write_or_undo};
use super::new_mode_files::{Files, call_only_skill, manifest, names};
use super::new_servers::{CopyServer, put_servers};
use crate::find_stack::stack;
use crate::mcp_servers::MCP_SCHEMA;
use crate::plugins::{market_entry, market_files, plugin_name_free, source_of};
use crate::registry::{PLUGINS, SKILLS};
use crate::stack_files::{check_name, parse, stack_lock, text_of};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use whystack_base::json_paths::pretty;

fn skill_files(stack: &Path, skill: &str, to: &str, out: &mut Files) -> Result<(), String> {
    let root = stack.join(SKILLS).join(skill);
    if !root.join("SKILL.md").is_file() {
        return Err(format!("{SKILLS}/ has no skill named {skill}"));
    }
    let mut dirs = vec![root.clone()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(&dir).map_err(|e| format!("cannot read {}: {e}", dir.display()))?.flatten() {
            let path = entry.path();
            let kind = entry.file_type().map_err(|e| e.to_string())?;
            let rel = path.strip_prefix(&root).unwrap_or(&path).to_string_lossy().to_string();
            if kind.is_dir() {
                dirs.push(path);
            } else if kind.is_file() {
                let text = fs::read_to_string(&path)
                    .map_err(|_| format!("{skill}/{rel} is not a text file, so the page cannot copy it"))?;
                out.push((format!("{to}/{rel}"), text));
            }
        }
    }
    Ok(())
}

pub fn plugin_files(stack: &Path, value: &Value, copy: CopyServer) -> Result<(Files, Files), String> {
    let name = text_of(value, "name")?.trim();
    check_name(name)?;
    let description = description_of(value)?;
    if stack.join(PLUGINS).join(name).exists() {
        return Err(format!("{PLUGINS}/ already has a plugin named {name}"));
    }
    let base = format!("{PLUGINS}/{name}");
    let mut mcp = json!({ "$schema": MCP_SCHEMA, "mcpServers": {} });
    let mut secrets = Files::new();
    put_servers(&mut mcp, name, value, copy, &mut secrets)?;
    let mut files = vec![
        (format!("{base}/plugin.json"), manifest(name, description, "tool")),
        (format!("{base}/mcp.json"), pretty(&mcp)),
    ];
    let body = format!("Say how agents use {name}.");
    files.extend(call_only_skill(&format!("{base}/skills/{name}"), name, description, &body));
    for skill in names(value, "skills")? {
        if skill == name {
            return Err(format!("{name} gets a skill of its own name already"));
        }
        skill_files(stack, &skill, &format!("{base}/skills/{skill}"), &mut files)?;
    }
    let entry = market_entry(name, &source_of(PLUGINS, name), description, true);
    files.extend(market_files(stack, &[entry])?);
    Ok((files, secrets))
}

pub fn plugin_json(body: &str, copy: CopyServer) -> Result<String, String> {
    let value = parse(body)?;
    let lock = stack_lock()?;
    let stack = stack()?;
    let name = text_of(&value, "name")?.trim();
    check_name(name)?;
    mode_name_free(name)?;
    plugin_name_free(name)?;
    let (files, secrets) = plugin_files(&stack, &value, copy)?;
    if value["dry"] == true {
        return Ok(json!({ "files": dry_files(&stack, &files) }).to_string());
    }
    write_or_undo(&stack, &files, &[stack.join(PLUGINS).join(name)], false)?;
    drop(lock);
    Ok(json!({ "ok": true, "name": name, "warnings": keep_secrets(&secrets) }).to_string())
}
