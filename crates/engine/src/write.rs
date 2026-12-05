use super::*;
use record::Entry;

pub fn parse(path: &Path, text: &str) -> Option<Value> {
    if path.extension().is_some_and(|e| e == "toml") {
        whystack_base::toml_text::parse(text).ok()
    } else if path.extension().is_some_and(|e| e == "json") {
        serde_json::from_str(text).ok()
    } else {
        None
    }
}

pub fn render(path: &Path, value: &Value) -> String {
    if path.extension().is_some_and(|e| e == "toml") {
        whystack_base::toml_text::to_toml(value)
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

pub fn to_write(c: &view::Change) -> Result<Write, String> {
    to_write_from(c, None)
}

pub fn to_write_from(c: &view::Change, before: Option<Option<String>>) -> Result<Write, String> {
    let path = c.real.clone();
    let now = fs::read_to_string(&path).ok();
    let new_v = c.new.as_deref().and_then(|n| parse(&path, n));
    let orig = match (&c.orig, &now) {
        (None, Some(n)) if now != c.new => {
            if new_v.is_none() || parse(&path, n).is_none() {
                return Err(format!("{} appeared after the plan, so whystack stopped and wrote no file. Run again", short(&path)));
            }
            Some(render(&path, &json!({})))
        }
        _ => c.orig.clone(),
    };
    let made = new_v.clone().filter(|v| orig.is_none() && v.is_object());
    let keyed = orig.as_deref().and_then(|o| parse(&path, o)).zip(new_v);
    let (text, kind, data) = match (&orig, &c.new, keyed) {
        (None, _, _) if made.is_some() => {
            let keys: Vec<Value> = json_paths::ops(&json!({}), made.as_ref().unwrap_or(&Value::Null))
                .iter()
                .map(|op| {
                    json!({ "path": op.path, "had": false, "old": Value::Null,
                        "new_had": op.value.is_some(), "new": op.value.clone().unwrap_or(Value::Null) })
                })
                .collect();
            (c.new.clone(), "keys", json!({ "keys": keys, "made": true }))
        }
        (None, _, _) => (c.new.clone(), "made", json!({})),
        (Some(old), None, _) => (None, "gone", json!({ "old": old, "mode": c.mode })),
        (Some(_), Some(new), Some((old_v, new_v))) => {
            let mut ops = json_paths::ops(&old_v, &new_v);
            for key in &c.keep {
                if !ops.iter().any(|o| o.path == *key) {
                    ops.push(json_paths::Op { path: key.clone(), value: json_paths::get(&new_v, key).cloned() });
                }
            }
            let cur = now.as_deref().and_then(|n| parse(&path, n));
            let text = match &cur {
                Some(cur) if now != orig => {
                    let merged = json_paths::apply_ops(cur, &ops);
                    if merged == *cur { now.clone().unwrap_or_default() } else { render(&path, &merged) }
                }
                _ => new.clone(),
            };
            let old_v = match before {
                Some(Some(text)) => parse(&path, &text).or(cur).unwrap_or(old_v),
                Some(None) => json!({}),
                None => cur.unwrap_or(old_v),
            };
            let keys: Vec<Value> = ops
                .iter()
                .map(|op| {
                    let found = json_paths::get(&old_v, &op.path).cloned();
                    json!({ "path": op.path, "had": found.is_some(), "old": found.unwrap_or(Value::Null),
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
        lost: false,
    };
    Ok(Write { path, text, mode: c.mode, entry })
}

pub fn put(w: &Write) -> Result<(), String> {
    match &w.text {
        Some(text) if fs::read_to_string(&w.path).ok().as_ref() == Some(text) => Ok(()),
        Some(text) => {
            if let Some(parent) = w.path.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("cannot make {}: {e}", short(parent)))?;
            }
            let mode = (!w.path.exists()).then_some(w.mode);
            whystack_base::safe_write::write(&w.path, text, mode).map_err(|e| format!("cannot write {}: {e}", short(&w.path)))
        }
        None => match fs::remove_file(&w.path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("cannot remove {}: {e}", short(&w.path))),
            _ => Ok(()),
        },
    }
}
