use super::new_mode_files::{Files, Lists, names, role_files};
use super::{is_plugin_ref, key_list, mode_name_free, tool_plugins, with_list, write_deps};
use crate::Stack;
use crate::find_stack::stack;
use crate::plugins::plugin_name_free;
use crate::registry::{MCP, SKILLS, copy_mode_skills, mode_path, names_in, on};
use crate::stack_files::{check_name, make_dir, no_links, parse, save, stack_lock, text_of};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

const MAX_DESCRIPTION: usize = 120;
pub const SECRETS: &str = "whystack-mcp-registry";

pub type CopyServer<'a> = &'a dyn Fn(&str) -> Result<Value, String>;

type Written = Vec<(PathBuf, Option<String>)>;

struct Plan {
    name: String,
    role: String,
    files: Files,
    dirs: Vec<PathBuf>,
    secrets: Files,
    deps: bool,
}

fn server_files(stack: &Path, value: &Value, copy: CopyServer) -> Result<(Files, Vec<String>, Files), String> {
    let mut files = Vec::new();
    let mut added: Vec<String> = Vec::new();
    let mut secrets = Vec::new();
    for server in value["servers"].as_array().into_iter().flatten() {
        let name = text_of(server, "name")?;
        check_name(name)?;
        let copied = if server["installed"] == true { Some(copy(name)?) } else { None };
        let definition = copied
            .as_ref()
            .unwrap_or(&server["definition"])
            .as_object()
            .ok_or_else(|| format!("the server {name} has no definition"))?;
        let path = format!("{MCP}/{name}.json");
        if stack.join(&path).exists() || added.iter().any(|n| n == name) {
            return Err(format!("{MCP}/ already has a server named {name}"));
        }
        let text =
            serde_json::to_string_pretty(&json!({ "mcpServers": { name: definition } })).unwrap_or_default() + "\n";
        for (key, secret) in server["secrets"].as_object().into_iter().flatten() {
            let secret = secret.as_str().unwrap_or_default();
            if secret.is_empty() {
                continue;
            }
            if text.contains(secret) {
                return Err(format!("the definition of {name} holds the value of {key}; write ${{{key}}} there"));
            }
            secrets.push((format!("{name}/{key}"), secret.to_string()));
        }
        files.push((path, text));
        added.push(name.to_string());
    }
    Ok((files, added, secrets))
}

fn picked_lists(stack: &Path, value: &Value, name: &str, added: Vec<String>) -> Result<Lists, String> {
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
    let mut mcp = names(value, "mcp")?;
    for server in &mcp {
        if !added.contains(server) && !stack.join(MCP).join(format!("{server}.json")).is_file() {
            return Err(format!("{MCP}/ has no server named {server}"));
        }
    }
    for server in added {
        if !mcp.contains(&server) {
            mcp.push(server);
        }
    }
    Ok(Lists { inherit, skills, mcp, plugins })
}

fn plan(value: &Value, copy: CopyServer) -> Result<Plan, String> {
    let name = text_of(value, "name")?.trim();
    check_name(name)?;
    let description = text_of(value, "description")?.trim();
    if description.is_empty() || description.contains('\n') {
        return Err("give a description of one line".to_string());
    }
    if description.chars().count() > MAX_DESCRIPTION {
        return Err(format!("keep the description to {MAX_DESCRIPTION} characters"));
    }
    let stack = stack()?;
    if !on(&stack) {
        return Err(format!("a new mode needs {SKILLS}/ in the stack"));
    }
    mode_name_free(name)?;
    plugin_name_free(name)?;
    let parent = value["parent"].as_str().unwrap_or_default().trim();
    let (server_files, added, secrets) = server_files(&stack, value, copy)?;
    let mut lists = picked_lists(&stack, value, name, added)?;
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
        lists.mcp = union("mcp", lists.mcp);
        parent
    };
    let mut files = role_files(&stack, role, name, description, &lists)?;
    files.extend(server_files);
    let dirs =
        [stack.join("roles").join(role).join(name), stack.join("roles").join(role), stack.join(SKILLS).join(name)]
            .into_iter()
            .filter(|d| !d.exists())
            .collect();
    Ok(Plan { name: name.to_string(), role: role.to_string(), files, dirs, secrets, deps: !lists.inherit.is_empty() })
}

fn role_server_plan(stack: &Path, value: &Value, copy: CopyServer) -> Result<(Files, Vec<String>, Files), String> {
    let role = text_of(value, "role")?;
    check_name(role)?;
    let mode = value["mode"].as_str().unwrap_or(role);
    check_name(mode)?;
    let (mut files, added, secrets) = server_files(stack, value, copy)?;
    let path = mode_path(role, mode);
    let text = fs::read_to_string(stack.join(&path)).map_err(|e| format!("cannot read {path}: {e}"))?;
    let (mut list, _) = key_list(&text, "mcp")?;
    let before = list.len();
    for item in value["names"].as_array().into_iter().flatten() {
        let name = item.as_str().ok_or("names must be a list of names")?;
        check_name(name)?;
        if !stack.join(MCP).join(format!("{name}.json")).is_file() {
            return Err(format!("{MCP}/ has no entry named {name}"));
        }
        if !list.iter().any(|n| n == name) {
            list.push(name.to_string());
        }
    }
    list.extend(added);
    if list.len() == before {
        return Err("there is no new server to add".to_string());
    }
    files.push((path, with_list(&text, "mcp", &list)?));
    Ok((files, list, secrets))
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

fn undo(written: Written, dirs: &[PathBuf]) {
    for (full, old) in written.into_iter().rev() {
        let _ = match old {
            Some(text) => whystack_base::safe_write::write(&full, text, None).map_err(|e| e.to_string()),
            None => fs::remove_file(&full).map_err(|e| e.to_string()),
        };
    }
    for dir in dirs {
        if dir.is_dir() && no_links(dir).is_ok() {
            let _ = fs::remove_dir_all(dir);
        }
    }
}

fn keep_secrets(secrets: &Files) -> Vec<String> {
    secrets
        .iter()
        .filter(|(account, secret)| whystack_base::secret_store::set(SECRETS, account, secret).is_err())
        .map(|(account, _)| format!("cannot keep the secret {account} in the Keychain"))
        .collect()
}

pub fn role_servers_json(body: &str, copy: CopyServer) -> Result<String, String> {
    let value = parse(body)?;
    let lock = stack_lock()?;
    let stack = stack()?;
    let (files, list, secrets) = role_server_plan(&stack, &value, copy)?;
    let (written, result) = write_files(&stack, &files);
    if let Err(e) = result {
        undo(written, &[]);
        return Err(format!("{e}. The page put the stack back as it was"));
    }
    drop(lock);
    let warnings = keep_secrets(&secrets);
    Ok(json!({ "ok": true, "names": list, "warnings": warnings }).to_string())
}

pub fn mode_json(body: &str, copy: CopyServer) -> Result<String, String> {
    let value = parse(body)?;
    let lock = stack_lock()?;
    let plan = plan(&value, copy)?;
    let stack = stack()?;
    if value["dry"] == true {
        let files: Vec<Value> = plan
            .files
            .iter()
            .map(|(path, text)| {
                let before = fs::read_to_string(stack.join(path)).ok();
                json!({ "path": path, "new": before.is_none(), "before": before.unwrap_or_default(), "after": text })
            })
            .collect();
        return Ok(json!({ "files": files, "role": plan.role }).to_string());
    }
    let (written, mut result) = write_files(&stack, &plan.files);
    if result.is_ok() && plan.deps {
        result = write_deps(&stack).map(|_| ());
    }
    if let Err(e) = result {
        undo(written, &plan.dirs);
        return Err(format!("{e}. The page put the stack back as it was"));
    }
    let mut warnings = Vec::new();
    if let Err(e) = Stack::load(&stack).and_then(|s| copy_mode_skills(&s, &plan.name)) {
        warnings.push(format!("whystack refresh {} failed: {e}", plan.name));
    }
    drop(lock);
    warnings.extend(keep_secrets(&plan.secrets));
    Ok(json!({ "ok": true, "mode": plan.name, "role": plan.role, "warnings": warnings }).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_copy(name: &str) -> Result<Value, String> {
        Err(format!("no {name}"))
    }

    #[test]
    fn adds_new_and_registry_servers_to_a_mode() {
        let dir = std::env::temp_dir().join(format!("whystack-roleservers-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("roles/design/design")).unwrap();
        fs::create_dir_all(dir.join("mcp-registry")).unwrap();
        fs::write(dir.join("roles/design/design/design.toml"), "mcp = [\"old\"]\n").unwrap();
        fs::write(dir.join("mcp-registry/notion.json"), "{}").unwrap();
        let url = json!({ "type": "streamable-http", "url": "https://example.com/mcp" });
        let body = json!({
            "role": "design",
            "names": ["notion", "notion"],
            "servers": [{ "name": "docs", "definition": url, "secrets": { "TOKEN": "s3cr3t" } }],
        });
        let (files, list, secrets) = role_server_plan(&dir, &body, &no_copy).unwrap();
        assert_eq!(list, ["old", "notion", "docs"]);
        assert_eq!(files[0].0, "mcp-registry/docs.json");
        assert_eq!(files[1].0, "roles/design/design/design.toml");
        assert!(files[1].1.contains("docs"));
        assert_eq!(secrets, [("docs/TOKEN".to_string(), "s3cr3t".to_string())]);
        assert!(role_server_plan(&dir, &json!({ "role": "design" }), &no_copy).is_err());
        assert!(role_server_plan(&dir, &json!({ "role": "design", "names": ["pr"] }), &no_copy).is_err());
        assert!(role_server_plan(&dir, &json!({ "role": "design", "names": ["../notion"] }), &no_copy).is_err());
        let taken = json!({ "role": "design", "servers": [{ "name": "notion", "definition": url }] });
        assert!(role_server_plan(&dir, &taken, &no_copy).is_err());
        let installed = json!({ "role": "design", "servers": [{ "name": "x", "installed": true }] });
        assert!(role_server_plan(&dir, &installed, &no_copy).is_err());
        assert!(role_server_plan(&dir, &json!({ "role": "none", "names": ["notion"] }), &no_copy).is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}
