use super::*;
use crate::staged_files::{self, Edit};
use crate::utils::list_text::{read, render};
use whystack_base::config_text;
use whystack_projects::files::no_link_at;
use whystack_providers::plugins::read_config;
use whystack_stack::find_stack::short;

fn start<'a>(path: &Path, text: &'a str) -> &'a str {
    if text.trim().is_empty() && !config_text::is_toml(path) { "{}\n" } else { text }
}

fn current(path: &Path, doc: &Value, key: &[&str]) -> Result<Vec<Value>, String> {
    match key.iter().try_fold(doc, |at, k| at.get(k)) {
        None => Ok(Vec::new()),
        Some(Value::Array(list)) => Ok(list.clone()),
        Some(_) => Err(format!("{} in {} is not a list", key.join("."), short(path))),
    }
}

pub fn add(path: &Path, text: &str, key: &[&str], item: Value) -> Result<String, String> {
    let text = start(path, text);
    let mut doc = read(path, text)?;
    let mut list = current(path, &doc, key)?;
    if list.contains(&item) {
        return Ok(text.to_string());
    }
    list.push(item);
    match key {
        [table, name] => doc[table][name] = json!(list),
        _ => doc[key[0]] = json!(list),
    }
    render(path, text, key, &doc)
}

pub fn drop(path: &Path, text: &str, key: &[&str], gone: impl Fn(&Value) -> bool) -> Result<String, String> {
    let text = start(path, text);
    let mut doc = read(path, text)?;
    let had = current(path, &doc, key)?;
    let list: Vec<&Value> = had.iter().filter(|v| !gone(v)).collect();
    if list.len() == had.len() {
        return Ok(text.to_string());
    }
    let list = (!list.is_empty()).then(|| json!(list));
    let whole = doc.as_object_mut().unwrap();
    if let [table, name] = key {
        let part = whole[*table].as_object_mut().unwrap();
        match list {
            Some(list) => part[*name] = list,
            None => _ = part.shift_remove(*name),
        }
        if part.is_empty() {
            whole.shift_remove(*table);
        }
    } else {
        match list {
            Some(list) => whole[key[0]] = list,
            None => _ = whole.shift_remove(key[0]),
        }
    }
    render(path, text, key, &doc)
}

pub fn save(
    project: Option<&Path>,
    path: &Path,
    note: &str,
    change: impl FnOnce(&str) -> Result<String, String>,
) -> Result<(), String> {
    if let Some(dir) = project {
        no_link_at(dir, path)?;
    }
    let old = read_config(path)?;
    let new = change(&old)?;
    if new == old || old.is_empty() && matches!(new.trim(), "" | "{}") {
        return Ok(());
    }
    let (edit, mode) = match project {
        Some(dir) => (Edit::project(HISTORY, dir, note), 0o644),
        None => (Edit::computer(HISTORY, note), 0o600),
    };
    staged_files::save(edit.write(path, &new, mode))
}
