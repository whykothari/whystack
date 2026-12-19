use super::mode_name_free;
use super::new_mode::{keep_secrets, undo, write_files};
use super::new_mode_files::{Files, names};
use super::new_servers::{CopyServer, put_servers};
use crate::find_stack::stack;
use crate::mcp_servers::MCP_SCHEMA;
use crate::plugins::{PLUGIN_SCHEMA, market_entry, market_files, plugin_name_free, source_of};
use crate::registry::{PLUGINS, SKILLS};
use crate::stack_files::{check_name, parse, stack_lock, text_of, yaml_quote};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

const MAX_DESCRIPTION: usize = 120;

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
    let description = text_of(value, "description")?.trim();
    if description.is_empty() || description.contains('\n') {
        return Err("give a description of one line".to_string());
    }
    if description.chars().count() > MAX_DESCRIPTION {
        return Err(format!("keep the description to {MAX_DESCRIPTION} characters"));
    }
    if stack.join(PLUGINS).join(name).exists() {
        return Err(format!("{PLUGINS}/ already has a plugin named {name}"));
    }
    let pretty = |v: &Value| serde_json::to_string_pretty(v).unwrap_or_default() + "\n";
    let base = format!("{PLUGINS}/{name}");
    let plugin = json!({
        "$schema": PLUGIN_SCHEMA,
        "name": name, "version": "0.1.0", "description": description,
        "extensions": { "com.whykothari.whystack": { "plugin-type": "tool" } },
    });
    let mut mcp = json!({ "$schema": MCP_SCHEMA, "mcpServers": {} });
    let mut secrets = Files::new();
    put_servers(&mut mcp, name, value, copy, &mut secrets)?;
    let mut files = vec![
        (format!("{base}/plugin.json"), pretty(&plugin)),
        (format!("{base}/mcp.json"), pretty(&mcp)),
        (
            format!("{base}/skills/{name}/SKILL.md"),
            format!(
                "---\nname: {name}\ndescription: {}\ndisable-model-invocation: true\n---\n\n# {name}\n\nSay how agents use {name}.\n",
                yaml_quote(description)
            ),
        ),
        (
            format!("{base}/skills/{name}/agents/openai.yaml"),
            "policy:\n  allow_implicit_invocation: false\n".to_string(),
        ),
    ];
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
        let files: Vec<Value> = files
            .iter()
            .map(|(path, text)| {
                let before = fs::read_to_string(stack.join(path)).ok();
                json!({ "path": path, "new": before.is_none(), "before": before.unwrap_or_default(), "after": text })
            })
            .collect();
        return Ok(json!({ "files": files }).to_string());
    }
    let (written, result) = write_files(&stack, &files);
    if let Err(e) = result {
        undo(written, &[stack.join(PLUGINS).join(name)]);
        return Err(format!("{e}. The page put the stack back as it was"));
    }
    drop(lock);
    Ok(json!({ "ok": true, "name": name, "warnings": keep_secrets(&secrets) }).to_string())
}
