use super::adapters::{home_servers, project_places};
use super::from_mac::build::{plugin_taken, put_servers};
use super::from_mac::secrets::{holds_secret, secret_server, secret_value};
use super::from_mac::skills::{self, free_name, slug};
use crate::device::adapters::hooks::import;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use whystack_projects::workspace;
use whystack_providers::mcp_servers::public_registry::env_name;
use whystack_stack::registry::{HOOKS, PLUGINS, SKILLS};
use whystack_stack::roles::SECRETS;
use whystack_stack::stack_files::{names_in, read_json, stack_lock};
use whystack_stack::{Stack, find_stack, registry};

#[derive(Default)]
pub struct Copied {
    rows: Vec<Value>,
    errors: Vec<String>,
}

impl Copied {
    fn add(&mut self, kind: &str, name: &str, project: &str, done: Result<Option<String>, String>) {
        match done {
            Ok(Some(new)) => self.rows.push(json!({ "kind": kind, "name": new, "project": project })),
            Ok(None) => (),
            Err(why) => self.errors.push(format!("{name} in {project} was not copied. {why}")),
        }
    }
}

fn copy_skill(stack: &Path, old: &str, path: &Path, project: &str) -> Result<Option<String>, String> {
    let folder = skills::read(path)?;
    let shelf = stack.join(SKILLS);
    let base = slug(old);
    let same = |name: &String| {
        name.starts_with(&base) && skills::read(&shelf.join(name)).is_ok_and(|other| other.same(&folder))
    };
    if names_in(&shelf).iter().any(same) {
        return Ok(None);
    }
    let name = free_name(&base, project, |n| shelf.join(n).exists());
    folder.copy_to(&shelf.join(&name), &name).map(|()| Some(name))
}

fn copy_hook(stack: &Path, old: &str, text: &str, project: &str) -> Result<Option<String>, String> {
    let want: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let shelf = stack.join(HOOKS);
    let same = |name: &String| {
        read_json(&shelf.join(name).join("hooks/hooks.json")).is_ok_and(|doc| doc["hooks"] == want["hooks"])
    };
    if text.contains(&*stack.to_string_lossy()) || names_in(&shelf).iter().any(same) {
        return Ok(None);
    }
    if holds_secret(text) {
        return Err("It holds a secret.".into());
    }
    let name = free_name(&slug(old), project, |n| plugin_taken(stack, n));
    import::add_off(stack.parent().unwrap_or(stack), stack, &name, text)?;
    Ok(Some(name))
}

fn copy_server(stack: &Path, row: &home_servers::Found, project: &str) -> Result<Option<String>, String> {
    let mut plugin = row.shape()?;
    let mut secrets = Vec::new();
    for field in ["env", "headers"] {
        for (key, value) in plugin.get_mut(field).and_then(Value::as_object_mut).into_iter().flatten() {
            let text = value.as_str().unwrap_or_default().to_string();
            if secret_value(key, &text) {
                *value = json!(format!("${{{}}}", env_name(key)));
                secrets.push((env_name(key), text));
            }
        }
    }
    if secret_server(&plugin) {
        return Err("It holds a secret in its arguments or its address.".into());
    }
    let shelf = stack.join(PLUGINS);
    let same = |name: &String| {
        let doc = read_json(&shelf.join(name).join("mcp.json")).unwrap_or_default();
        doc["mcpServers"].as_object().is_some_and(|m| m.len() == 1 && m.values().any(|v| *v == plugin))
    };
    if names_in(&shelf).iter().any(same) {
        return Ok(None);
    }
    let name = free_name(&slug(&row.name), project, |n| plugin_taken(stack, n));
    for (key, secret) in secrets {
        whystack_base::secret_store::set(SECRETS, &format!("{name}/{key}"), &secret)
            .map_err(|e| format!("The Keychain did not keep its secret: {e}."))?;
    }
    put_servers(stack, &[json!({ "name": name, "definition": plugin })])?;
    let market = Stack::load(stack)?.market["name"].as_str().unwrap_or_default().to_string();
    import::set_on(stack.parent().unwrap_or(stack), stack, &format!("{name}@{market}"), &[])?;
    Ok(Some(name))
}

pub fn copy_project(stack: &Path, dir: &Path, out: &mut Copied) {
    let project = dir.file_name().unwrap_or_default().to_string_lossy().into_owned();
    for root in project_places::SKILLS {
        for (old, path) in skills::folders(&dir.join(root)) {
            if !skills::in_stack(&path) {
                out.add("skill", &old, &project, copy_skill(stack, &old, &path, &project));
            }
        }
    }
    for (old, text) in import::project_hooks(dir) {
        out.add("hook", &old, &project, copy_hook(stack, &old, &text, &project));
    }
    for row in home_servers::in_project(dir).into_iter().filter(home_servers::Found::has_address) {
        out.add("server", &row.name, &project, copy_server(stack, &row, &project));
    }
}

fn copy_from(path: &Path) -> Result<Copied, String> {
    let mut out = Copied::default();
    let stack = find_stack::stack()?;
    if !registry::on(&stack) {
        return Ok(out);
    }
    let hidden = workspace::hidden()?;
    let mut dirs: Vec<PathBuf> = if workspace::holds_projects(path) {
        let nodes = workspace::projects_in(path, &hidden);
        nodes.iter().filter_map(|n| n["dir"].as_str()).filter_map(|d| workspace::expand(d).ok()).collect()
    } else {
        vec![path.to_path_buf()]
    };
    dirs.retain(|dir| !stack.starts_with(dir) && !dir.starts_with(&stack));
    let _lock = stack_lock()?;
    for dir in dirs {
        copy_project(&stack, &dir, &mut out);
    }
    Ok(out)
}

fn with_copies(body: &str, add: fn(&str) -> Result<String, String>) -> Result<String, String> {
    let mut answer: Value = serde_json::from_str(&add(body)?).map_err(|e| e.to_string())?;
    let found = match find_stack::stack() {
        Ok(_) => workspace::path_of(body)
            .and_then(|path| fs::canonicalize(path).map_err(|e| e.to_string()))
            .and_then(|path| copy_from(&path)),
        Err(_) => Ok(Copied::default()),
    };
    let found = found.unwrap_or_else(|e| Copied { errors: vec![e], ..Copied::default() });
    answer["copied"] = json!(found.rows);
    answer["copyErrors"] = json!(found.errors);
    Ok(answer.to_string())
}

pub fn add_json(body: &str) -> Result<String, String> {
    with_copies(body, workspace::add_json)
}

pub fn add_folder_json(body: &str) -> Result<String, String> {
    with_copies(body, workspace::add_folder_json)
}
