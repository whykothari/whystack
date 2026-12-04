use serde_json::{Map, Value};

pub fn to_toml(value: &Value) -> String {
    let mut out = String::new();
    if let Value::Object(map) = value {
        table(&mut out, &[], map);
    }
    out
}

fn is_table_list(value: &Value) -> bool {
    value
        .as_array()
        .is_some_and(|a| !a.is_empty() && a.iter().all(Value::is_object))
}

fn table(out: &mut String, path: &[String], map: &Map<String, Value>) {
    for (key, value) in map {
        if value.is_null() || value.is_object() || is_table_list(value) {
            continue;
        }
        out.push_str(&format!("{} = {}\n", key_text(key), inline(value)));
    }
    for (key, value) in map {
        let mut sub = path.to_vec();
        sub.push(key.clone());
        match value {
            Value::Object(child) => {
                let plain = child
                    .values()
                    .any(|v| !v.is_null() && !v.is_object() && !is_table_list(v));
                if plain || child.is_empty() {
                    header(out, &format!("[{}]", dotted(&sub)));
                }
                table(out, &sub, child);
            }
            Value::Array(items) if is_table_list(value) => {
                for item in items {
                    header(out, &format!("[[{}]]", dotted(&sub)));
                    if let Value::Object(child) = item {
                        table(out, &sub, child);
                    }
                }
            }
            _ => {}
        }
    }
}

fn header(out: &mut String, text: &str) {
    if !out.is_empty() {
        out.push('\n');
    }
    out.push_str(text);
    out.push('\n');
}

fn dotted(path: &[String]) -> String {
    path.iter()
        .map(|k| key_text(k))
        .collect::<Vec<_>>()
        .join(".")
}

pub fn key_text(key: &str) -> String {
    let bare = !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if bare { key.to_string() } else { quote(key) }
}

pub fn quote(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                out.push_str(&format!("\\u{:04X}", c as u32))
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn inline(value: &Value) -> String {
    match value {
        Value::String(s) => quote(s),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => match (n.as_i64(), n.as_u64(), n.as_f64()) {
            (Some(i), _, _) => i.to_string(),
            (_, Some(u), _) => u.to_string(),
            (_, _, Some(f)) if f.fract() == 0.0 && f.abs() < 1e15 => format!("{f:.1}"),
            _ => n.to_string(),
        },
        Value::Array(items) => {
            let parts: Vec<String> = items
                .iter()
                .filter(|v| !v.is_null())
                .map(inline)
                .collect();
            format!("[{}]", parts.join(", "))
        }
        Value::Object(map) => {
            let parts: Vec<String> = map
                .iter()
                .filter(|(_, v)| !v.is_null())
                .map(|(k, v)| format!("{} = {}", key_text(k), inline(v)))
                .collect();
            if parts.is_empty() {
                "{}".to_string()
            } else {
                format!("{{ {} }}", parts.join(", "))
            }
        }
        Value::Null => String::new(),
    }
}

pub fn parse(text: &str) -> Result<Value, String> {
    let value: toml::Value = toml::from_str(text).map_err(|e| e.to_string())?;
    serde_json::to_value(value).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn writes_toml_that_reads_back() {
        let value = json!({
            "model": "x", "n": 3, "f": 1.5, "list": [".git", ".whystack"],
            "plugins": { "engineering@whystack": { "enabled": true } },
            "projects": { "/a b/c": { "trust_level": "trusted" } },
            "skills": { "config": [{ "name": "a", "enabled": false }] },
            "empty": {}, "gone": null,
            "mcp_servers": { "p": { "command": "x", "env": { "K": "v\"q" } } }
        });
        let text = to_toml(&value);
        assert!(text.contains("list = [\".git\", \".whystack\"]"));
        assert!(text.contains("[plugins.\"engineering@whystack\"]"));
        assert!(text.contains("[[skills.config]]"));
        let mut want = value.clone();
        want.as_object_mut().unwrap().remove("gone");
        assert_eq!(parse(&text).unwrap(), want);
    }
}
