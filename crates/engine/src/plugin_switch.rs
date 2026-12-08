use crate::staged_files::{self, Edit};
use whystack_stack::find_stack::{home, root, short};
use whystack_providers::plugins::*;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

pub fn edit_toml(
    project: Option<&Path>,
    path: &Path,
    table: &str,
    name: &str,
    key: &str,
    value: Option<Value>,
) -> Result<(), String> {
    let _lock = config_lock();
    edit_toml_locked(project, path, table, name, key, value)
}

pub fn edit_toml_locked(
    project: Option<&Path>,
    path: &Path,
    table: &str,
    name: &str,
    key: &str,
    value: Option<Value>,
) -> Result<(), String> {
    let Some(new) = toml_edit(path, table, name, key, value)? else {
        return Ok(());
    };
    let note = format!("set {key} of {name} in {}", short(path));
    let edit = match project {
        Some(dir) => Edit::project(HISTORY, dir, &note),
        None => Edit::computer(HISTORY, &note),
    };
    staged_files::save(edit.write(path, &new, 0o600))
}

pub fn clear_claude_project(dir: &Path, id: &str) -> Result<(), String> {
    let path = dir.join(".claude/settings.local.json");
    let Ok(text) = fs::read_to_string(&path) else {
        return Ok(());
    };
    let mut value: Value = serde_json::from_str(&text)
        .map_err(|e| format!("{} is not valid JSON: {e}", short(&path)))?;
    let Some(plugins) = value["enabledPlugins"].as_object_mut() else {
        return Ok(());
    };
    if plugins.shift_remove(id).is_none() {
        return Ok(());
    }
    if plugins.is_empty()
        && let Some(object) = value.as_object_mut()
    {
        object.shift_remove("enabledPlugins");
    }
    let text = serde_json::to_string_pretty(&value).map_err(|e| e.to_string())? + "\n";
    let note = format!("cleared the project setting of {id}");
    staged_files::save(Edit::project(HISTORY, dir, &note).write(&path, &text, 0o600))
}

pub fn trust_codex_project(home: &Path, dir: &Path) -> Result<(), String> {
    if codex_trusted(home, dir) {
        return Ok(());
    }
    let path = dir.to_string_lossy();
    edit_toml(
        None,
        &codex_config(home),
        "projects",
        &path,
        "trust_level",
        Some(json!("trusted")),
    )
}

pub fn set_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let agent = value["agent"].as_str().ok_or("agent is missing")?;
    let what = value["what"].as_str().ok_or("what is missing")?;
    if !AGENTS.contains(&agent) {
        return Err(format!("the page cannot change plugins in {agent}"));
    }
    if what == "trust" {
        if agent != "codex" {
            return Err("only Codex has project trust on this page".into());
        }
        let dir =
            resolve(value["dir"].as_str().unwrap_or_default())?.ok_or("pick a project to trust")?;
        let home = home().ok_or("cannot find your home folder")?;
        trust_codex_project(&home, &dir)?;
        return Ok(json!({ "ok": true }).to_string());
    }
    let tool = value["tool"].as_str().ok_or("tool is missing")?;
    let on = value["on"].as_bool();
    let m = market()?;
    if !m.tools.iter().any(|t| t == tool) {
        return Err(format!("{tool} is not a tool plugin in the marketplace"));
    }
    let home = home().ok_or("cannot find your home folder")?;
    let repo = root()?;
    let id = format!("{tool}@{}", m.name);
    let state = |h: &Path| {
        if agent == "claude" {
            read_claude(h, &m, &repo)
        } else {
            read_codex(h, &m, &repo)
        }
    };
    let config = codex_config(&home);
    match what {
        "mac" => {
            let on = on.ok_or("on is missing")?;
            if on {
                ensure_market(agent, &home, &m, &repo)?;
                if agent == "claude" {
                    run(agent, &home, &["plugin", "install", &id, "--scope", "user"])?;
                    run(agent, &home, &["plugin", "disable", &id, "--scope", "user"])?;
                } else {
                    run(agent, &home, &["plugin", "add", &id])?;
                    edit_toml(None, &config, "plugins", &id, "enabled", Some(json!(false)))?;
                }
            } else if agent == "claude" {
                run(
                    agent,
                    &home,
                    &["plugin", "uninstall", &id, "--scope", "user"],
                )?;
            } else {
                run(agent, &home, &["plugin", "remove", &id])?;
            }
        }
        "every" => {
            let on = on.ok_or("on is missing")?;
            if !state(&home).added.contains(&id) {
                return Err(format!("add {tool} to this computer in {agent} first"));
            }
            if agent == "claude" {
                let verb = if on { "enable" } else { "disable" };
                run(agent, &home, &["plugin", verb, &id, "--scope", "user"])?;
            } else {
                edit_toml(None, &config, "plugins", &id, "enabled", Some(json!(on)))?;
            }
        }
        "project" => {
            let dir = resolve(value["dir"].as_str().unwrap_or_default())?
                .ok_or("pick a project for a project setting")?;
            let file = if agent == "claude" {
                dir.join(".claude/settings.local.json")
            } else {
                dir.join(".codex/config.toml")
            };
            whystack_projects::files::no_links_between(&dir, &file)?;
            if fs::symlink_metadata(&file).is_ok_and(|m| m.file_type().is_symlink()) {
                return Err(format!(
                    "{} is a link, so the page does not write through it",
                    short(&file)
                ));
            }
            if on == Some(true) && !state(&home).added.contains(&id) {
                return Err(format!("add {tool} to this computer in {agent} first"));
            }
            if agent == "claude" {
                match on {
                    Some(on) => {
                        let verb = if on { "enable" } else { "disable" };
                        run(agent, &dir, &["plugin", verb, &id, "--scope", "local"])?;
                    }
                    None => clear_claude_project(&dir, &id)?,
                }
            } else {
                if on.is_some() && !codex_trusted(&home, &dir) {
                    return Err(
                        "trust this project in Codex first, with the Trust button on this page"
                            .into(),
                    );
                }
                edit_toml(
                    Some(&dir),
                    &dir.join(".codex/config.toml"),
                    "plugins",
                    &id,
                    "enabled",
                    on.map(|b| json!(b)),
                )?;
            }
        }
        _ => return Err(format!("unknown setting {what}")),
    }
    Ok(json!({ "ok": true }).to_string())
}

pub const HISTORY: &str = "plugin_history";
