use super::*;
use record::Entry;

pub fn parse(path: &Path, text: &str) -> Option<Value> {
    if path.extension().is_some_and(|e| e == "toml") {
        crate::tomlout::parse(text).ok()
    } else if path.extension().is_some_and(|e| e == "json") {
        serde_json::from_str(text).ok()
    } else {
        None
    }
}

pub fn render(path: &Path, value: &Value) -> String {
    if path.extension().is_some_and(|e| e == "toml") {
        crate::tomlout::to_toml(value)
    } else {
        pretty(value)
    }
}

pub struct Write {
    pub path: PathBuf,
    pub text: Option<String>,
    pub mode: u32,
    pub entry: Entry,
}

pub fn to_write(c: &view::Change) -> Write {
    let path = c.real.clone();
    let now = fs::read_to_string(&path).ok();
    let keyed = c.orig.as_deref().and_then(|o| parse(&path, o)).zip(c.new.as_deref().and_then(|n| parse(&path, n)));
    let (text, kind, data) = match (&c.orig, &c.new, keyed) {
        (None, _, _) => (c.new.clone(), "made", json!({})),
        (Some(old), None, _) => (None, "gone", json!({ "old": old })),
        (Some(_), Some(new), Some((old_v, new_v))) => {
            let ops = jsonpath::ops(&old_v, &new_v);
            let text = match now.as_deref().and_then(|n| parse(&path, n)) {
                Some(cur) if now != c.orig => {
                    let merged = jsonpath::apply_ops(&cur, &ops);
                    if merged == cur { now.clone().unwrap_or_default() } else { render(&path, &merged) }
                }
                _ => new.clone(),
            };
            let keys: Vec<Value> = ops
                .iter()
                .map(|op| {
                    let old = jsonpath::get(&old_v, &op.path).cloned().unwrap_or(Value::Null);
                    json!({ "path": op.path, "had": !old.is_null(), "old": old,
                        "new_had": op.value.is_some(), "new": op.value.clone().unwrap_or(Value::Null) })
                })
                .collect();
            (Some(text), "keys", json!({ "keys": keys }))
        }
        (Some(old), Some(new), None) => (Some(new.clone()), "whole", json!({ "old": old })),
    };
    let entry = Entry {
        path: path.clone(),
        kind: kind.to_string(),
        old_hash: record::hash_of(&now),
        new_hash: record::hash_of(&text),
        data: Some(data),
    };
    Write { path, text, mode: c.mode, entry }
}

pub fn put(w: &Write) -> Result<(), String> {
    match &w.text {
        Some(text) if fs::read_to_string(&w.path).ok().as_ref() == Some(text) => Ok(()),
        Some(text) => {
            if let Some(parent) = w.path.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("cannot make {}: {e}", short(parent)))?;
            }
            let mode = (!w.path.exists()).then_some(w.mode);
            crate::atomic::write(&w.path, text, mode).map_err(|e| format!("cannot write {}: {e}", short(&w.path)))
        }
        None => match fs::remove_file(&w.path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("cannot remove {}: {e}", short(&w.path))),
            _ => Ok(()),
        },
    }
}
