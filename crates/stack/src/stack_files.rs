use crate::find_stack::{root, stack};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

pub fn names_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| !n.starts_with('.'))
        .collect();
    names.sort();
    names
}

pub fn read_json(path: &Path) -> Result<Value, String> {
    let text =
        fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{} is not valid JSON: {e}", path.display()))
}

pub fn toml_json(path: &Path) -> Result<Value, String> {
    let text =
        fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let value: toml::Value =
        toml::from_str(&text).map_err(|e| format!("{} is not valid TOML: {e}", path.display()))?;
    serde_json::to_value(value).map_err(|e| e.to_string())
}

pub fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect()
}

pub const MAX_FILE: usize = 512 * 1024;

pub const TEXT_TYPES: [&str; 8] = ["md", "toml", "json", "yaml", "yml", "py", "sh", "txt"];

pub fn parse(body: &str) -> Result<Value, String> {
    serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))
}

pub fn text_of<'a>(value: &'a Value, key: &str) -> Result<&'a str, String> {
    value[key]
        .as_str()
        .ok_or_else(|| format!("{key} is missing"))
}

pub fn check_name(name: &str) -> Result<(), String> {
    let ok = !name.is_empty()
        && name.len() <= 64
        && !name.starts_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if ok {
        Ok(())
    } else {
        Err(format!(
            "{name:?} is not a valid name; use lowercase letters, digits, and dashes"
        ))
    }
}

pub fn stack_path(path: &str) -> Result<PathBuf, String> {
    let parts: Vec<&str> = path.split('/').collect();
    let safe = |part: &&str| {
        !part.is_empty()
            && *part != "."
            && *part != ".."
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
    };
    if parts.len() < 2
        || !parts.iter().all(safe)
        || !["roles", "tools", "agents"].contains(&parts[0])
    {
        return Err(format!("{path} is not a stack path"));
    }
    Ok(stack()?.join(path))
}

pub fn no_links(full: &Path) -> Result<(), String> {
    let root = root()?;
    let rest = full
        .strip_prefix(&root)
        .map_err(|_| "the path is not in the stack".to_string())?;
    let mut at = root.clone();
    for part in rest.components() {
        at.push(part);
        match fs::symlink_metadata(&at) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(format!(
                    "{} is a link, so the page does not change what is in it",
                    in_repo(&at)
                ));
            }
            Ok(_) => {}
            Err(_) => break,
        }
    }
    Ok(())
}

pub fn make_dir(dir: &Path) -> Result<(), String> {
    no_links(dir)?;
    fs::create_dir_all(dir).map_err(|e| format!("cannot make {}: {e}", in_repo(dir)))
}

pub fn in_repo(path: &Path) -> String {
    let root = root().unwrap_or_default();
    path.strip_prefix(&root)
        .unwrap_or(path)
        .display()
        .to_string()
}

pub fn write_file(file: &Path, text: &str) -> Result<(), String> {
    no_links(file)?;
    fs::write(file, text).map_err(|e| format!("cannot write {}: {e}", in_repo(file)))
}

pub fn check_syntax(path: &str, text: &str) -> Result<(), String> {
    if path.ends_with(".toml") {
        toml::from_str::<toml::Table>(text)
            .map_err(|e| format!("{path} is not valid TOML: {e}"))?;
    } else if path.ends_with(".json") {
        serde_json::from_str::<Value>(text)
            .map_err(|e| format!("{path} is not valid JSON: {e}"))?;
    }
    Ok(())
}

pub fn save(full: &Path, path: &str, text: &str) -> Result<(), String> {
    check_syntax(path, text)?;
    no_links(full)?;
    whystack_base::safe_write::write(full, text, None).map_err(|e| format!("cannot write {path}: {e}"))
}

pub fn write_json(body: &str) -> Result<String, String> {
    let value = parse(body)?;
    let _lock = stack_lock()?;
    let path = text_of(&value, "path")?;
    let text = text_of(&value, "text")?;
    let full = stack_path(path)?;
    let kind = path.rsplit('.').next().unwrap_or("");
    if !path.contains('.') || !TEXT_TYPES.contains(&kind) {
        return Err(format!(
            "the page edits only text files: {}",
            TEXT_TYPES.join(", ")
        ));
    }
    if !full.parent().is_some_and(Path::is_dir) {
        return Err(format!("the folder of {path} does not exist"));
    }
    save(&full, path, text)?;
    Ok(json!({ "ok": true, "path": path }).to_string())
}

pub fn owner_dir(owner: &str) -> Result<PathBuf, String> {
    let (kind, name) = owner
        .split_once('/')
        .ok_or("owner is not roles/<role> or tools/<tool>")?;
    if !["roles", "tools"].contains(&kind) {
        return Err("owner is not roles/<role> or tools/<tool>".to_string());
    }
    check_name(name)?;
    let dir = stack()?.join(kind).join(name);
    if dir.is_dir() {
        Ok(dir)
    } else {
        Err(format!("{owner} does not exist"))
    }
}

pub fn yaml_quote(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

pub fn stack_lock() -> Result<crate::repo::RunLock, String> {
    crate::repo::stack_writer()
}

pub fn write_new(file: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = file.parent() {
        make_dir(parent)?;
    }
    write_file(file, text)
}

pub fn top_file(path: &str) -> Result<(PathBuf, String), String> {
    let full = root()?.join(path);
    let text = fs::read_to_string(&full).map_err(|e| format!("cannot read {path}: {e}"))?;
    Ok((full, text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_paths_and_names() {
        assert!(check_name("pen-design").is_ok());
        assert!(check_name("Pen").is_err());
        assert!(check_name("../x").is_err());
        for bad in [
            "../x/SKILL.md",
            "roles/../../x",
            "bin/whystack",
            "roles",
            "roles//x",
            "/roles/x",
        ] {
            assert!(stack_path(bad).is_err(), "{bad}");
        }
    }
}
