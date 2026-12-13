use super::{is_plugin_ref, write_deps};
use crate::find_stack::{root, stack};
use crate::plugins::{CLAUDE_MARKETPLACE, plugin_type};
use crate::registry::{MCP, SKILLS, mode_path};
use crate::stack_files::{check_name, parse, save, stack_lock, stack_path, text_of, top_file};
use crate::text_checks::{first_table, matching, toml_array};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

pub type KeyList = (Vec<String>, Option<(usize, usize)>);

pub fn key_list(text: &str, key: &str) -> Result<KeyList, String> {
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if trimmed.starts_with('[') {
            break;
        }
        if let Some(rest) = trimmed.strip_prefix(key)
            && rest.trim_start().starts_with('=')
        {
            let open = at + line.find('[').ok_or(format!("{key} is not a list"))?;
            let close = matching(text, open).ok_or(format!("the {key} list has no end"))?;
            let bad = || format!("{key} must be a list of names");
            let table: toml::Table =
                toml::from_str(&format!("{key} = {}\n", &text[open..=close])).map_err(|_| bad())?;
            let items = table[key]
                .as_array()
                .ok_or_else(bad)?
                .iter()
                .map(|v| v.as_str().map(str::to_string).ok_or_else(bad))
                .collect::<Result<Vec<_>, _>>()?;
            return Ok((items, Some((open, close + 1))));
        }
        at += line.len();
    }
    Ok((Vec::new(), None))
}

pub fn with_list(text: &str, key: &str, list: &[String]) -> Result<String, String> {
    let (_, span) = key_list(text, key)?;
    Ok(match span {
        Some((start, end)) => {
            let one_line = !text[start..end].contains('\n');
            format!("{}{}{}", &text[..start], toml_array(list, one_line), &text[end..])
        }
        None => {
            let at = first_table(text);
            let sep = if at > 0 && !text[..at].ends_with('\n') { "\n" } else { "" };
            format!("{}{sep}{key} = {}\n{}", &text[..at], toml_array(list, true), &text[at..])
        }
    })
}

pub fn add_to_list(full: &Path, path: &str, key: &str, name: &str) -> Result<(), String> {
    let text = fs::read_to_string(full).map_err(|e| format!("cannot read {path}: {e}"))?;
    let (mut list, _) = key_list(&text, key)?;
    if list.iter().any(|n| n == name) {
        return Ok(());
    }
    list.push(name.to_string());
    save(full, path, &with_list(&text, key, &list)?)
}

pub fn remove_from_list(full: &Path, path: &str, key: &str, name: &str) -> Result<(), String> {
    let text = fs::read_to_string(full).map_err(|e| format!("cannot read {path}: {e}"))?;
    let (list, span) = key_list(&text, key)?;
    if span.is_none() || !list.iter().any(|n| n == name) {
        return Ok(());
    }
    let list: Vec<String> = list.into_iter().filter(|n| n != name).collect();
    save(full, path, &with_list(&text, key, &list)?)
}

pub fn tool_plugins() -> Result<Vec<String>, String> {
    let (_, text) = top_file(CLAUDE_MARKETPLACE)?;
    let market: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let stack_dir = stack()?;
    Ok(market["plugins"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| plugin_type(&stack_dir, p) == "tool")
        .filter_map(|p| p["name"].as_str().map(str::to_string))
        .collect())
}

type Change = (PathBuf, String, String, String);

fn targets<'a>(value: &'a Value, role: &str, key: &str) -> Result<Vec<(String, &'a Value)>, String> {
    let mode = value["mode"].as_str().unwrap_or(role);
    check_name(mode)?;
    let mut out = vec![(mode.to_string(), &value[key])];
    for item in value["also"].as_array().into_iter().flatten() {
        let other = text_of(item, "mode")?;
        check_name(other)?;
        if !out.iter().any(|(n, _)| n == other) {
            out.push((other.to_string(), &item[key]));
        }
    }
    Ok(out)
}

fn change(role: &str, mode: &str, edit: impl FnOnce(&str) -> Result<String, String>) -> Result<Change, String> {
    let path = mode_path(role, mode);
    let full = stack_path(&path)?;
    let text = fs::read_to_string(&full).map_err(|e| format!("cannot read {path}: {e}"))?;
    let new = edit(&text)?;
    Ok((full, path, text, new))
}

fn put_back(changes: &[Change], error: String) -> String {
    let failed: Vec<&str> = changes
        .iter()
        .filter(|(full, _, old, _)| whystack_base::safe_write::write(full, old, None).is_err())
        .map(|(_, path, _, _)| path.as_str())
        .collect();
    if failed.is_empty() {
        format!("{error}. The page put each file back as it was")
    } else {
        format!("{error}. The page could not put back {}", failed.join(", "))
    }
}

fn save_all(changes: &[Change]) -> Result<(), String> {
    for (at, (full, path, _, new)) in changes.iter().enumerate() {
        if let Err(e) = save(full, path, new) {
            return Err(put_back(&changes[..at], e));
        }
    }
    Ok(())
}

pub fn role_tools_json(body: &str) -> Result<String, String> {
    let value = parse(body)?;
    let lock = stack_lock()?;
    let role = text_of(&value, "role")?;
    check_name(role)?;
    let tool_names = tool_plugins()?;
    let mut changes = Vec::new();
    let mut lists = Vec::new();
    for (mode, tools) in targets(&value, role, "tools")? {
        let wanted: Vec<String> =
            tools.as_array().ok_or("tools is missing")?.iter().filter_map(|t| t.as_str().map(str::to_string)).collect();
        if let Some(bad) = wanted.iter().find(|t| !tool_names.contains(t)) {
            return Err(format!("{bad} is not a tool plugin in the marketplace"));
        }
        changes.push(change(role, &mode, |text| {
            let (old, _) = key_list(text, "inherit")?;
            let mut list: Vec<String> = old.into_iter().filter(|e| !tool_names.contains(e)).collect();
            list.extend(wanted.iter().cloned());
            lists.push(list.clone());
            with_list(text, "inherit", &list)
        })?);
    }
    save_all(&changes)?;
    if let Err(e) = write_deps(&root()?) {
        return Err(put_back(&changes, e));
    }
    drop(lock);
    Ok(json!({ "ok": true, "inherit": lists[0] }).to_string())
}

fn listed_names(stack: &Path, key: &str, value: &Value) -> Result<Vec<String>, String> {
    let mut list: Vec<String> = Vec::new();
    for item in value.as_array().ok_or("names is missing")? {
        let name = item.as_str().ok_or("names must be a list of names")?;
        if key == "plugins" {
            if !is_plugin_ref(name) {
                return Err(format!("{name} is not a plugin id; use name@marketplace"));
            }
        } else {
            check_name(name)?;
            let (shelf, found) = match key {
                "skills" => (SKILLS, stack.join(SKILLS).join(name).join("SKILL.md")),
                "mcp" => (MCP, stack.join(MCP).join(format!("{name}.json"))),
                _ => return Err(format!("{key} is not a list of a mode")),
            };
            if !found.is_file() {
                return Err(format!("{shelf}/ has no entry named {name}"));
            }
        }
        if !list.iter().any(|n| n == name) {
            list.push(name.to_string());
        }
    }
    Ok(list)
}

pub fn role_list_json(body: &str) -> Result<String, String> {
    let value = parse(body)?;
    let _lock = stack_lock()?;
    let role = text_of(&value, "role")?;
    check_name(role)?;
    let key = text_of(&value, "key")?;
    let stack = stack()?;
    let mut changes = Vec::new();
    let mut lists = Vec::new();
    for (mode, names) in targets(&value, role, "names")? {
        let list = listed_names(&stack, key, names)?;
        changes.push(change(role, &mode, |text| with_list(text, key, &list))?);
        lists.push(list);
    }
    save_all(&changes)?;
    Ok(json!({ "ok": true, "names": lists[0] }).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_each_mode_once() {
        let value = json!({ "mode": "a", "names": [1], "also": [{ "mode": "b", "names": [2] }, { "mode": "a", "names": [3] }] });
        let list = targets(&value, "r", "names").unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!((list[1].0.as_str(), list[1].1), ("b", &json!([2])));
        assert!(targets(&json!({ "also": [{ "mode": "../x" }] }), "r", "names").is_err());
        assert_eq!(targets(&json!({}), "r", "names").unwrap()[0].0, "r");
    }

    #[test]
    fn writes_a_list_in_place_or_before_the_first_table() {
        let text = "inherit = []\nskills = [\"a\"]\n[x]\ny = 1\n";
        let out = with_list(text, "skills", &["a".into(), "b".into()]).unwrap();
        assert!(out.contains("skills = [\"a\", \"b\"]\n[x]"), "{out}");
        let out = with_list(text, "mcp", &["s".into()]).unwrap();
        assert!(out.contains("mcp = [\"s\"]\n[x]"), "{out}");
    }

    #[test]
    fn takes_only_names_that_the_registries_hold() {
        let dir = std::env::temp_dir().join(format!("whystack-rolelist-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("skills-registry/tdd")).unwrap();
        fs::create_dir_all(dir.join("mcp-registry")).unwrap();
        fs::write(dir.join("skills-registry/tdd/SKILL.md"), "x").unwrap();
        fs::write(dir.join("mcp-registry/notion.json"), "{}").unwrap();
        assert_eq!(listed_names(&dir, "skills", &json!(["tdd", "tdd"])).unwrap(), ["tdd"]);
        assert_eq!(listed_names(&dir, "mcp", &json!(["notion"])).unwrap(), ["notion"]);
        assert!(listed_names(&dir, "skills", &json!([])).unwrap().is_empty());
        assert!(listed_names(&dir, "skills", &json!(["pr"])).is_err());
        assert!(listed_names(&dir, "skills", &json!(["../tdd"])).is_err());
        assert!(listed_names(&dir, "inherit", &json!(["tdd"])).is_err());
        assert!(listed_names(&dir, "mcp", &json!("notion")).is_err());
        assert_eq!(listed_names(&dir, "plugins", &json!(["a@b", "a@b"])).unwrap(), ["a@b"]);
        assert!(listed_names(&dir, "plugins", &json!(["a"])).is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}
