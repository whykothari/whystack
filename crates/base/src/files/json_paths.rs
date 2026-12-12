use serde_json::{Map, Value, json};

pub type Path = Vec<String>;

pub fn pretty(value: &Value) -> String {
    let mut text = serde_json::to_string_pretty(value).unwrap_or_default();
    text.push('\n');
    text
}

pub fn get<'a>(value: &'a Value, path: &[String]) -> Option<&'a Value> {
    path.iter().try_fold(value, |v, k| v.as_object()?.get(k))
}

pub fn set(value: &mut Value, path: &[String], new: Value) {
    let Some((last, parents)) = path.split_last() else {
        *value = new;
        return;
    };
    let mut at = value;
    for key in parents {
        if !at.is_object() {
            *at = json!({});
        }
        at = at
            .as_object_mut()
            .map(|m| m.entry(key.clone()).or_insert_with(|| json!({})))
            .unwrap_or_else(|| unreachable!());
    }
    if !at.is_object() {
        *at = json!({});
    }
    if let Some(map) = at.as_object_mut() {
        map.insert(last.clone(), new);
    }
}

pub fn del(value: &mut Value, path: &[String]) {
    let Some((last, parents)) = path.split_last() else {
        return;
    };
    let mut at = value;
    for key in parents {
        match at.as_object_mut().and_then(|m| m.get_mut(key)) {
            Some(next) => at = next,
            None => return,
        }
    }
    if let Some(map) = at.as_object_mut() {
        map.shift_remove(last);
    }
}

pub fn leaf_paths(value: &Value) -> Vec<Path> {
    let mut out = Vec::new();
    walk(value, &mut Vec::new(), &mut out);
    out
}

fn walk(value: &Value, at: &mut Path, out: &mut Vec<Path>) {
    match value {
        Value::Object(map) => {
            for (k, v) in map {
                at.push(k.clone());
                walk(v, at, out);
                at.pop();
            }
        }
        _ if !at.is_empty() => out.push(at.clone()),
        _ => {}
    }
}

pub fn keep_old(file: &Value, paths: &[Path]) -> Value {
    Value::Array(
        paths
            .iter()
            .map(|p| {
                let found = get(file, p).cloned().unwrap_or(Value::Null);
                json!({ "path": p, "had": !found.is_null(), "value": found })
            })
            .collect(),
    )
}

pub fn path_of(entry: &Value) -> Path {
    entry["path"].as_array().into_iter().flatten().filter_map(|k| k.as_str().map(str::to_string)).collect()
}

pub fn note_wrote(old: &mut Value, file: &Value) {
    for entry in old.as_array_mut().into_iter().flatten() {
        entry["wrote"] = get(file, &path_of(entry)).cloned().unwrap_or(Value::Null);
    }
}

pub fn put_back(file: &Value, old: &Value) -> Value {
    let mut out = file.clone();
    for entry in old.as_array().into_iter().flatten() {
        let path = path_of(entry);
        let now = get(&out, &path).cloned().unwrap_or(Value::Null);
        if entry.get("wrote").is_some_and(|w| *w != now) {
            continue;
        }
        if entry["had"] == Value::Bool(true) {
            set(&mut out, &path, entry["value"].clone());
        } else {
            del(&mut out, &path);
        }
        for end in (1..path.len()).rev() {
            if get(&out, &path[..end]) == Some(&json!({})) {
                del(&mut out, &path[..end]);
            }
        }
    }
    out
}

pub fn merge(left: &Value, right: &Value) -> Value {
    match (left, right) {
        (Value::Object(a), Value::Object(b)) => {
            let mut out = a.clone();
            for (k, v) in b {
                let merged = match out.get(k) {
                    Some(old) => merge(old, v),
                    None => v.clone(),
                };
                out.insert(k.clone(), merged);
            }
            Value::Object(out)
        }
        _ => right.clone(),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Op {
    pub path: Path,
    pub value: Option<Value>,
}

pub fn ops(old: &Value, new: &Value) -> Vec<Op> {
    let mut out = Vec::new();
    diff(old, new, &mut Vec::new(), &mut out);
    out
}

pub fn is_server(at: &[String]) -> bool {
    at.len() >= 2 && ["mcpServers", "mcp_servers"].contains(&at[at.len() - 2].as_str())
}

pub type Key = (Path, Option<Value>, Option<Value>);

fn take_out(root: &mut Value, at: &[String], added: &Value) {
    let (Value::Object(added), Some(Value::Object(_))) = (added, get(root, at)) else {
        del(root, at);
        return;
    };
    for (name, value) in added {
        let mut here = at.to_vec();
        here.push(name.clone());
        take_out(root, &here, value);
    }
    if get(root, at).is_some_and(|v| v.as_object().is_some_and(Map::is_empty)) {
        del(root, at);
    }
}

pub fn history_keys(ops: &[Op], old: &Value, written: &Value) -> Vec<Key> {
    let mut out: Vec<Key> = Vec::new();
    for op in ops {
        let Some(n) = (1..=op.path.len()).find(|&n| is_server(&op.path[..n])) else {
            out.push((op.path.clone(), get(old, &op.path).cloned(), op.value.clone()));
            continue;
        };
        let at = op.path[..n].to_vec();
        if out.iter().any(|(p, ..)| *p == at) {
            continue;
        }
        let new = get(written, &at).cloned();
        let back = match &new {
            Some(server) if op.path.len() > n => {
                let mut back = server.clone();
                for leaf in ops.iter().filter(|o| o.path.len() > n && o.path.starts_with(&at)) {
                    match (get(old, &leaf.path), &leaf.value) {
                        (Some(v), _) => set(&mut back, &leaf.path[n..], v.clone()),
                        (None, Some(added)) => take_out(&mut back, &leaf.path[n..], added),
                        (None, None) => del(&mut back, &leaf.path[n..]),
                    }
                }
                Some(back)
            }
            _ => get(old, &at).cloned(),
        };
        out.push((at, back, new));
    }
    out
}

fn diff(old: &Value, new: &Value, at: &mut Path, out: &mut Vec<Op>) {
    match (old, new) {
        (Value::Object(a), Value::Object(b)) => {
            for (k, v) in b {
                at.push(k.clone());
                match a.get(k) {
                    Some(o) => diff(o, v, at, out),
                    None => out.push(Op { path: at.clone(), value: Some(v.clone()) }),
                }
                at.pop();
            }
            for k in a.keys().filter(|k| !b.contains_key(*k)) {
                at.push(k.clone());
                out.push(Op { path: at.clone(), value: None });
                at.pop();
            }
        }
        _ if old != new => out.push(Op { path: at.clone(), value: Some(new.clone()) }),
        _ => {}
    }
}

pub fn apply_ops(value: &Value, ops: &[Op]) -> Value {
    let mut out = value.clone();
    for op in ops {
        match &op.value {
            Some(v) => set(&mut out, &op.path, v.clone()),
            None => del(&mut out, &op.path),
        }
    }
    out
}

pub fn merge_ops(value: &Value, ops: &[Op]) -> Value {
    let mut out = value.clone();
    for op in ops {
        match (&op.value, get(&out, &op.path)) {
            (Some(v @ Value::Object(_)), Some(cur @ Value::Object(_))) => {
                let merged = merge(cur, v);
                set(&mut out, &op.path, merged);
            }
            (Some(v), _) => set(&mut out, &op.path, v.clone()),
            (None, _) => del(&mut out, &op.path),
        }
    }
    out
}

pub fn object() -> Value {
    Value::Object(Map::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(parts: &[&str]) -> Path {
        parts.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn keeps_and_puts_back_like_jq() {
        let file = json!({ "a": { "b": 1 }, "keep": 2 });
        let old = keep_old(&file, &[p(&["a", "b"]), p(&["x", "y"])]);
        let changed = json!({ "a": { "b": 5 }, "x": { "y": 3 }, "keep": 2 });
        assert_eq!(put_back(&changed, &old), file);
        let mut owned = keep_old(&file, &[p(&["a", "b"]), p(&["x", "y"])]);
        note_wrote(&mut owned, &changed);
        let edited = json!({ "a": { "b": 7 }, "x": { "y": 3 }, "keep": 2 });
        assert_eq!(put_back(&edited, &owned), json!({ "a": { "b": 7 }, "keep": 2 }));
        assert_eq!(leaf_paths(&json!({ "a": { "b": [1] }, "c": {} })), vec![p(&["a", "b"])]);
    }

    #[test]
    fn ops_carry_a_change_onto_a_newer_file() {
        let old = json!({ "a": 1, "b": { "c": 2 }, "gone": { "x": 1 } });
        let new = json!({ "a": 1, "b": { "c": 3, "d": 4 } });
        let found = ops(&old, &new);
        let now = json!({ "a": 1, "b": { "c": 2 }, "gone": { "x": 1 }, "act": true });
        assert_eq!(apply_ops(&now, &found), json!({ "a": 1, "b": { "c": 3, "d": 4 }, "act": true }));
    }

    #[test]
    fn a_changed_server_is_one_op() {
        let old = json!({ "mcp_servers": { "x": { "command": "a", "args": ["1"] } } });
        let new = json!({ "mcp_servers": { "x": { "command": "a", "args": ["2"] } } });
        let leaf = ops(&old, &new);
        assert_eq!(leaf[0].path, p(&["mcp_servers", "x", "args"]));
        let now = json!({ "mcp_servers": { "x": { "command": "b", "args": ["2"] } } });
        let back = json!({ "command": "b", "args": ["1"] });
        assert_eq!(
            history_keys(&leaf, &old, &now),
            vec![(p(&["mcp_servers", "x"]), Some(back), Some(now["mcp_servers"]["x"].clone()))]
        );
    }

    #[test]
    fn a_new_server_object_keeps_what_another_process_added() {
        let old = json!({ "mcpServers": { "x": { "command": "a" } } });
        let new = json!({ "mcpServers": { "x": { "command": "a", "env": { "A": "1" } } } });
        let now = json!({ "mcpServers": { "x": { "command": "a", "env": { "A": "1", "B": "2" } } } });
        let keys = history_keys(&ops(&old, &new), &old, &now);
        assert_eq!(keys[0].1, Some(json!({ "command": "a", "env": { "B": "2" } })));
        let alone = history_keys(&ops(&old, &new), &old, &new);
        assert_eq!(alone[0].1, Some(json!({ "command": "a" })));
    }

    #[test]
    fn a_new_object_keeps_what_an_act_added() {
        let cur = json!({ "enabledPlugins": { "core@x": true } });
        let ops = ops(&json!({}), &json!({ "enabledPlugins": { "role@x": false } }));
        assert_eq!(merge_ops(&cur, &ops), json!({ "enabledPlugins": { "core@x": true, "role@x": false } }));
    }
}
