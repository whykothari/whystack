use super::*;
use json_paths::Op;
use whystack_base::config_text::{is_toml, parse, render};
use whystack_base::toml_text::key_text;
use whystack_providers::plugins::set_line;

pub fn text(path: &Path, base: Option<&str>, last: Option<&str>, now: Option<&str>) -> Option<String> {
    let owned = |t: Option<&str>| t.map(str::to_string);
    if now == last {
        return owned(base);
    }
    let object = |t: Option<&str>| match t {
        Some(t) => parse(path, t).filter(Value::is_object),
        None => Some(json!({})),
    };
    let (Some(now_text), Some(_)) = (now, last) else {
        return owned(now);
    };
    let (Some(old), Some(wrote), Some(have)) = (object(base), object(last), object(Some(now_text))) else {
        return owned(now);
    };
    let want = value(&old, &wrote, &have);
    if want == old {
        return owned(base);
    }
    if want == have {
        return owned(now);
    }
    Some(edited(path, base.unwrap_or_default(), &old, &want))
}

pub fn value(base: &Value, last: &Value, now: &Value) -> Value {
    let mut out = base.clone();
    for op in json_paths::ops(last, now) {
        let server = (1..=op.path.len()).find(|&n| json_paths::is_server(&op.path[..n])).map(|n| &op.path[..n]);
        if let Some(at) = server.filter(|at| json_paths::get(base, at) != json_paths::get(last, at)) {
            match json_paths::get(now, at) {
                Some(server) => json_paths::set(&mut out, at, server.clone()),
                None => json_paths::del(&mut out, at),
            }
            continue;
        }
        let wrote = json_paths::get(last, &op.path);
        match (&op.value, wrote, json_paths::get(base, &op.path)) {
            (Some(Value::Array(have)), Some(Value::Array(wrote)), was) => {
                let list = list(was.and_then(Value::as_array).map_or(&[], Vec::as_slice), wrote, have);
                if was.is_some() || !list.is_empty() {
                    json_paths::set(&mut out, &op.path, Value::Array(list));
                }
            }
            (Some(have), ..) => json_paths::set(&mut out, &op.path, have.clone()),
            (None, ..) => json_paths::del(&mut out, &op.path),
        }
    }
    out
}

fn list(base: &[Value], last: &[Value], now: &[Value]) -> Vec<Value> {
    let gone = last.iter().filter(|v| !now.contains(v));
    let mut out: Vec<Value> = base.to_vec();
    for item in gone {
        out.retain(|v| v != item);
    }
    out.extend(now.iter().filter(|v| !last.contains(v) && !base.contains(v)).cloned());
    out
}

fn edited(path: &Path, text: &str, old: &Value, want: &Value) -> String {
    let lines = is_toml(path).then(|| toml_lines(text, &json_paths::ops(old, want))).flatten();
    lines.filter(|new| parse(path, new).as_ref() == Some(want)).unwrap_or_else(|| render(path, want))
}

fn toml_lines(text: &str, ops: &[Op]) -> Option<String> {
    let mut out = text.to_string();
    for op in ops {
        let leaves = match &op.value {
            Some(value @ Value::Object(_)) => json_paths::leaf_paths(value)
                .into_iter()
                .map(|leaf| (op.path.iter().chain(&leaf).cloned().collect(), json_paths::get(value, &leaf).cloned()))
                .collect(),
            value => vec![(op.path.clone(), value.clone())],
        };
        for (at, value) in leaves {
            let (key, table) = at.split_last().filter(|(_, table)| !table.is_empty())?;
            let table = table.iter().map(|k| key_text(k)).collect::<Vec<_>>().join(".");
            out = set_line(&out, &table, &key_text(key), value.map(|v| v.to_string()).as_deref());
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn merged(file: &str, base: Option<&str>, last: &str, now: &str) -> Option<String> {
        text(Path::new(file), base, Some(last), Some(now))
    }

    #[test]
    fn an_untouched_file_gives_the_first_text_back() {
        let base = "{\n    \"a\": 1 }";
        assert_eq!(merged("a.json", Some(base), "{\"a\":2}", "{\"a\":2}").as_deref(), Some(base));
        assert_eq!(merged("a.json", Some(base), "{\"a\":2}", "{ \"a\": 2 }").as_deref(), Some(base));
        assert_eq!(merged("a.json", None, "{\"a\":2}", "{\"a\":2}"), None);
        assert_eq!(merged("a.json", None, "{\"a\":2}", "{\"a\": 2}"), None);
    }

    #[test]
    fn later_edits_of_the_user_stay() {
        let base = r#"{"model":"x","hooks":{"Stop":["mine"]}}"#;
        let last = r#"{"model":"y","hooks":{"Stop":["mine","stack"]},"on":{"p@stack":true}}"#;
        let now = r#"{"model":"y","hooks":{"Stop":["mine","stack","new"]},"on":{"p@stack":true,"q":true},"z":1}"#;
        let got: Value = serde_json::from_str(&merged("a.json", Some(base), last, now).unwrap()).unwrap();
        assert_eq!(got, json!({ "model": "x", "hooks": { "Stop": ["mine", "new"] }, "on": { "q": true }, "z": 1 }));
    }

    #[test]
    fn a_server_that_the_user_changed_stays_whole() {
        let last = r#"{"mcpServers":{"s":{"command":"a","args":["1"]}}}"#;
        let now = r#"{"mcpServers":{"s":{"command":"a","args":["2"]}}}"#;
        let got: Value = serde_json::from_str(&merged("a.json", Some("{}"), last, now).unwrap()).unwrap();
        assert_eq!(got, json!({ "mcpServers": { "s": { "command": "a", "args": ["2"] } } }));
    }

    #[test]
    fn a_toml_file_keeps_its_comments() {
        let base = "# my note\nmodel = \"x\"\n";
        let last = "model = \"x\"\n\n[plugins.\"p@stack\"]\nenabled = true\n";
        let now = format!("{last}\n[projects.\"/work/a\"]\ntrust_level = \"trusted\"\n");
        let got = merged("config.toml", Some(base), last, &now).unwrap();
        assert_eq!(got, "# my note\nmodel = \"x\"\n\n[projects.\"/work/a\"]\ntrust_level = \"trusted\"\n");
    }

    #[test]
    fn a_text_file_that_the_user_changed_stays() {
        assert_eq!(merged("a.md", Some("old"), "stack", "mine").as_deref(), Some("mine"));
        assert_eq!(text(Path::new("a.json"), Some("{}"), Some("{\"a\":1}"), None), None);
    }
}
