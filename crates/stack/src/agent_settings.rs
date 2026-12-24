use crate::Stack;
use crate::check_all::Report;
use crate::find_stack::stack;
use crate::stack_files::toml_json;
use serde_json::{Map, Value, json};
use std::fs;
use std::path::PathBuf;

pub const STACK_FILE: &str = "agents/stack.toml";

pub fn stack_file() -> Result<(PathBuf, String), String> {
    let full = stack()?.join(STACK_FILE);
    if !crate::repo::is_plain_file(&stack()?, &full) {
        return Err(format!("{STACK_FILE} is not a plain file in the stack, so the page does not read it"));
    }
    let text = fs::read_to_string(&full).map_err(|e| format!("cannot read {STACK_FILE}: {e}"))?;
    Ok((full, text))
}

pub use whystack_base::json_paths::merge as jq_merge;

pub fn strip(value: &Value) -> Value {
    let Value::Object(map) = value else {
        return value.clone();
    };
    let mut out = Map::new();
    for (k, v) in map {
        if v.is_null() {
            continue;
        }
        let s = strip(v);
        let keep = !v.is_object() || v.as_object().is_some_and(Map::is_empty) || s != json!({});
        if keep {
            out.insert(k.clone(), s);
        }
    }
    Value::Object(out)
}

fn offs(s: &Value, harness: &str) -> Vec<Value> {
    let mut list: Vec<Value> = s["skills"]["off"].as_array().cloned().unwrap_or_default();
    list.extend(s[harness]["skills"]["off"].as_array().cloned().unwrap_or_default());
    list
}

fn has_offs(s: &Value, harness: &str) -> bool {
    !s["skills"]["off"].is_null() || !s[harness]["skills"]["off"].is_null()
}

fn skills_off(s: &Value, harness: &str) -> Value {
    if !has_offs(s, harness) {
        return Value::Null;
    }
    let names = offs(s, harness).into_iter().filter_map(|v| v.as_str().map(str::to_string));
    if harness == "claude" {
        json!({ "skillOverrides": Value::Object(names.map(|k| (k, json!("off"))).collect()) })
    } else {
        let config: Vec<Value> = names.map(|n| json!({ "name": n, "enabled": false })).collect();
        json!({ "skills": { "config": config } })
    }
}

const KEPT: [(&str, &str); 3] =
    [("claude", "enabledPlugins"), ("claude", "extraKnownMarketplaces"), ("codex", "plugins")];

pub fn prefs_from(stack: &Value, harness: &str) -> Value {
    let mut out = Map::new();
    for (h, key) in &KEPT {
        if *h != harness {
            continue;
        }
        let mut value = stack[harness][*key].clone();
        if *key == "extraKnownMarketplaces" {
            value = match (crate::registry::known_marketplaces(stack), value) {
                (Value::Null, own) => own,
                (added, Value::Null) => added,
                (added, own) => jq_merge(&added, &own),
            };
        }
        if !value.is_null() {
            out.insert((*key).to_string(), value);
        }
    }
    match skills_off(stack, harness) {
        Value::Null => strip(&Value::Object(out)),
        off => strip(&jq_merge(&Value::Object(out), &off)),
    }
}

impl Stack {
    pub fn stack_file(&self) -> PathBuf {
        self.root.join("agents/stack.toml")
    }

    pub fn stack_prefs(&self, harness: &str) -> Result<Value, String> {
        Ok(prefs_from(&toml_json(&self.stack_file())?, harness))
    }
}

pub fn check_stack_file(r: &mut Report) {
    let file = r.stack.stack_file();
    if toml_json(&file).is_err() {
        r.fail(&file, "is not valid TOML");
    }
    let text = fs::read_to_string(&file).unwrap_or_default();
    if text.contains("/Users/") || text.contains("/home/") {
        r.fail(&file, "holds a device path; use ~/ instead");
    }
    for e in
        crate::registry::added_registries(&toml_json(&file).unwrap_or_default()).into_iter().filter_map(Result::err)
    {
        r.fail(&file, e);
    }
    for mode in crate::roles::mode_names(&r.stack.root).unwrap_or_default() {
        let Some(file) = r.stack.config_of(&mode) else {
            continue;
        };
        let Ok(value) = toml_json(&file) else {
            continue;
        };
        let gone: Vec<&str> = ["network", "claude", "codex"].into_iter().filter(|k| !value[*k].is_null()).collect();
        if !gone.is_empty() {
            r.fail(
                &file,
                format!("has [{}]. A mode sets only skills, plugins, and MCP servers, so remove it", gone.join("], [")),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_like_jq() {
        let a = json!({ "a": { "b": 1, "c": 2 }, "d": 1 });
        let b = json!({ "a": { "b": null }, "d": { "e": 1 } });
        assert_eq!(jq_merge(&a, &b), json!({ "a": { "b": null, "c": 2 }, "d": { "e": 1 } }));
        assert_eq!(strip(&json!({ "a": null, "b": {}, "c": { "d": null }, "e": 1 })), json!({ "b": {}, "e": 1 }));
    }

    #[test]
    fn keeps_plugins_with_no_skills_off() {
        let (harness, key) = KEPT[0];
        let stack = json!({ harness: { key: { "p@m": true } } });
        assert_eq!(prefs_from(&stack, harness), json!({ key: { "p@m": true } }));
    }

    #[test]
    fn keeps_only_skills_and_plugins() {
        let stack = json!({ "ui": { "theme": "auto" }, "privacy": { "share": false }, "network": { "allow": ["a.com"] },
            "skills": { "off": ["x"] }, "claude": { "outputStyle": "s", "hooks": { "Stop": [] }, "enabledPlugins": { "p@m": true } },
            "codex": { "personality": "friendly", "plugins": { "p@m": { "enabled": true } } } });
        assert_eq!(
            prefs_from(&stack, "claude"),
            json!({ "enabledPlugins": { "p@m": true }, "skillOverrides": { "x": "off" } })
        );
        assert_eq!(
            prefs_from(&stack, "codex"),
            json!({ "plugins": { "p@m": { "enabled": true } }, "skills": { "config": [{ "name": "x", "enabled": false }] } })
        );
    }
}
