use super::*;
use crate::utils::list_text;
use whystack_base::config_text;
use whystack_base::toml_text;
use whystack_providers::mcp_servers::adapters::{editable, off_list, section, server_keys};
use whystack_providers::plugins::set_line;

pub enum Change<'a> {
    Put(&'a Value),
    Remove,
    On(bool),
}

pub fn change(agent: &str, path: &Path, text: &str, name: &str, change: Change) -> Result<String, String> {
    if config_text::is_toml(path) {
        return toml_change(agent, text, name, change);
    }
    let mut value = json_of(path, text)?;
    let servers = section(agent, &mut value)?;
    match change {
        Change::Put(server) => {
            if servers.contains_key(name) {
                return Err(format!("{} already has {name}. Check the servers again.", short(path)));
            }
            servers.insert(name.into(), server.clone());
        }
        Change::Remove => {
            servers.shift_remove(name);
        }
        Change::On(on) => {
            let entry = servers.get_mut(name).and_then(Value::as_object_mut).ok_or("The agent has no such server.")?;
            let (key, off) = if agent == "pi" { ("enabled", json!(false)) } else { ("disabled", json!(true)) };
            if on {
                entry.shift_remove(key);
            } else {
                entry.insert(key.into(), off);
            }
        }
    }
    Ok(pretty(&value))
}

fn json_of(path: &Path, text: &str) -> Result<Value, String> {
    if text.is_empty() {
        return Ok(json!({}));
    }
    editable(path, text)?;
    serde_json::from_str(text).map_err(|_| format!("Invalid JSON in {}.", short(path)))
}

fn toml_change(agent: &str, text: &str, name: &str, change: Change) -> Result<String, String> {
    let [table] = server_keys(agent) else { return Err("Unknown MCP settings.".into()) };
    let before = toml_text::parse(text)?;
    let mut want = before.clone();
    let header = format!("{table}.{}", toml_text::key_text(name));
    let new = match change {
        Change::Put(server) => {
            if before[table].get(name).is_some() {
                return Err(format!("The agent already has {name}. Check the servers again."));
            }
            section(agent, &mut want)?.insert(name.into(), server.clone());
            let added = toml_text::to_toml(&json!({ *table: { name: server } }));
            let old = text.trim_end();
            if old.is_empty() { added } else { format!("{old}\n\n{added}") }
        }
        Change::Remove => {
            let entry = section(agent, &mut want)?.shift_remove(name).unwrap_or(Value::Null);
            entry
                .as_object()
                .into_iter()
                .flatten()
                .fold(text.to_string(), |text, (key, _)| set_line(&text, &header, key, None))
        }
        Change::On(on) => {
            let entry = section(agent, &mut want)?.get_mut(name).and_then(Value::as_object_mut);
            let entry = entry.ok_or("The agent has no such server.")?;
            if on {
                entry.shift_remove("enabled");
            } else {
                entry.insert("enabled".into(), json!(false));
            }
            set_line(text, &header, "enabled", (!on).then_some("false"))
        }
    };
    checked(agent, &new, want)
}

fn checked(agent: &str, text: &str, mut want: Value) -> Result<String, String> {
    let refused = || "whystack cannot edit this TOML layout safely. Change the server in the file.".to_string();
    let mut got = toml_text::parse(text).map_err(|_| refused())?;
    for value in [&mut got, &mut want] {
        if section(agent, value)?.is_empty() {
            for key in server_keys(agent) {
                value.as_object_mut().ok_or_else(refused)?.shift_remove(*key);
            }
        }
    }
    if got == want { Ok(text.to_string()) } else { Err(refused()) }
}

pub fn list_name(path: &Path, text: &str, key: &str, name: &str, listed: bool) -> Result<Option<String>, String> {
    let toml = config_text::is_toml(path);
    let mut value = match text.trim().is_empty() {
        true => json!({}),
        false => list_text::read(path, text)?,
    };
    let mut names = off_list(&value, key)?;
    if names.iter().any(|n| n == name) == listed {
        return Ok(None);
    }
    names.retain(|n| n != name);
    if listed {
        names.push(name.into());
    }
    let map = value.as_object_mut().ok_or("The settings must be an object.")?;
    if names.is_empty() {
        map.shift_remove(key);
    } else {
        map.insert(key.into(), json!(names));
    }
    let new = if toml { root_line(text, key, &names, &value) } else { list_text::render(path, text, &[key], &value) };
    new.map(Some)
}

fn root_line(text: &str, key: &str, names: &[String], want: &Value) -> Result<String, String> {
    let refused = || format!("whystack cannot edit {key} safely in this file.");
    let mut lines: Vec<&str> = text.lines().collect();
    let is_key = |l: &&str| l.trim_start().strip_prefix(key).is_some_and(|rest| rest.trim_start().starts_with('='));
    let root = lines.iter().position(|l| l.trim_start().starts_with('[')).unwrap_or(lines.len());
    let found = lines[..root].iter().position(is_key);
    let at = match found {
        Some(start) => {
            let end = (start..lines.len())
                .find(|&i| toml_text::parse(&lines[start..=i].join("\n")).is_ok())
                .ok_or_else(refused)?;
            if lines[start..=end].iter().any(|l| l.contains('#')) {
                return Err(refused());
            }
            lines.drain(start..=end);
            start
        }
        None => {
            lines[..root].iter().rposition(|l| !l.trim().is_empty() && !l.trim().starts_with('#')).map_or(0, |i| i + 1)
        }
    };
    let line = format!("{key} = {}", json!(names));
    if !names.is_empty() {
        lines.insert(at, &line);
    }
    let new = if lines.is_empty() { String::new() } else { lines.join("\n") + "\n" };
    if toml_text::parse(&new).ok().as_ref() == Some(want) { Ok(new) } else { Err(refused()) }
}
