use crate::Stack;
use crate::check_all::Report;
use crate::stack_files::{names_in, strings, toml_json};
use crate::find_stack::stack;
use crate::text_checks::is_domain;
use serde_json::{Map, Value, json};
use std::fs;
use std::path::PathBuf;

pub const STACK_FILE: &str = "agents/stack.toml";

pub fn stack_file() -> Result<(PathBuf, String), String> {
    let full = stack()?.join(STACK_FILE);
    if !crate::repo::is_plain_file(&stack()?, &full) {
        return Err(format!(
            "{STACK_FILE} is not a plain file in the stack, so the page does not read it"
        ));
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

fn at<'a>(v: &'a Value, path: &[&str]) -> &'a Value {
    path.iter().fold(v, |v, k| &v[*k])
}

fn offs(s: &Value, harness: &str) -> Vec<Value> {
    let mut list: Vec<Value> = s["skills"]["off"].as_array().cloned().unwrap_or_default();
    list.extend(
        s[harness]["skills"]["off"]
            .as_array()
            .cloned()
            .unwrap_or_default(),
    );
    list
}

fn has_offs(s: &Value, harness: &str) -> bool {
    !s["skills"]["off"].is_null() || !s[harness]["skills"]["off"].is_null()
}

fn own(s: &Value, harness: &str) -> Value {
    let mut base = match &s[harness] {
        Value::Null => json!({}),
        v => v.clone(),
    };
    if let Value::Object(m) = &mut base {
        m.shift_remove("skills");
    }
    base
}

fn privacy(s: &Value, harness: &str) -> Value {
    if s["privacy"]["share"] != Value::Bool(false) {
        return Value::Null;
    }
    match harness {
        "claude" => json!({ "feedbackDrafts": "off", "feedbackSurveyRate": 0, "env": {
            "DISABLE_TELEMETRY": "1", "DISABLE_ERROR_REPORTING": "1", "DISABLE_BUG_COMMAND": "1",
            "DISABLE_FEEDBACK_COMMAND": "1", "CLAUDE_CODE_DISABLE_FEEDBACK_SURVEY": "1" } }),
        _ => json!({ "analytics": { "enabled": false }, "feedback": { "enabled": false } }),
    }
}

fn claude_prefs(s: &Value) -> Value {
    let net = &s["network"];
    let overrides = if has_offs(s, "claude") {
        Value::Object(
            offs(s, "claude")
                .into_iter()
                .filter_map(|v| v.as_str().map(|k| (k.to_string(), json!("off"))))
                .collect(),
        )
    } else {
        Value::Null
    };
    let sandbox = if net.is_null() {
        Value::Null
    } else {
        json!({ "enabled": true, "failIfUnavailable": net["require_sandbox"],
            "allowUnsandboxedCommands": net["unsandboxed_retry"],
            "network": { "allowedDomains": if net["allow"].is_null() { json!([]) } else { net["allow"].clone() },
                "allowLocalBinding": net["local"] },
            "filesystem": { "denyRead": net["deny_read"] } })
    };
    json!({
        "theme": at(s, &["ui", "theme"]), "prefersReducedMotion": at(s, &["ui", "reduced_motion"]),
        "showTurnDuration": at(s, &["ui", "turn_duration"]), "worktree": { "baseRef": at(s, &["worktree", "base"]) },
        "autoMemoryEnabled": at(s, &["memory", "auto"]), "autoContinueAtUsageLimit": at(s, &["usage", "auto_continue"]),
        "remoteControlAtStartup": at(s, &["remote_control", "at_startup"]), "skillOverrides": overrides, "sandbox": sandbox,
    })
}

fn codex_prefs(s: &Value) -> Value {
    let net = &s["network"];
    let theme = match at(s, &["ui", "theme"]) {
        Value::String(t) if t == "auto" => json!("system"),
        other => other.clone(),
    };
    let motion = match at(s, &["ui", "reduced_motion"]) {
        Value::Null => Value::Null,
        Value::Bool(false) => json!("off"),
        _ => json!("on"),
    };
    let proxy = if net.is_null() {
        Value::Null
    } else {
        let domains: Map<String, Value> = strings(&net["allow"])
            .into_iter()
            .map(|d| (d, json!("allow")))
            .collect();
        json!({ "enabled": true, "allow_local_binding": net["local"], "domains": domains })
    };
    let skills = if has_offs(s, "codex") {
        let config: Vec<Value> = offs(s, "codex")
            .into_iter()
            .map(|n| json!({ "name": n, "enabled": false }))
            .collect();
        json!({ "config": config })
    } else {
        Value::Null
    };
    json!({
        "desktop": { "appearanceTheme": theme, "reduced-motion-preference": motion,
            "worktree-keep-count": at(s, &["worktree", "keep"]),
            "keepRemoteControlAwakeWhilePluggedIn": at(s, &["remote_control", "awake_on_power"]) },
        "features": { "memories": at(s, &["memory", "auto"]), "network_proxy": proxy },
        "sandbox_workspace_write": if net.is_null() { Value::Null } else { json!({ "network_access": true }) },
        "web_search": net["web_search"], "skills": skills,
    })
}

pub fn prefs_from(stack: &Value, harness: &str) -> Value {
    let overlay = if harness == "claude" {
        claude_prefs(stack)
    } else {
        codex_prefs(stack)
    };
    let merged = jq_merge(&own(stack, harness), &overlay);
    let merged = match privacy(stack, harness) {
        Value::Null => merged,
        extra => jq_merge(&merged, &extra),
    };
    strip(&merged)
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
    let mut files = vec![file];
    for role in r.stack.roles() {
        let dir = r.stack.root.join(format!("roles/{role}/config"));
        files.extend(
            names_in(&dir)
                .into_iter()
                .filter(|n| n.ends_with(".toml"))
                .map(|n| dir.join(n)),
        );
    }
    for file in files.into_iter().filter(|f| f.is_file()) {
        let Ok(value) = toml_json(&file) else {
            continue;
        };
        let bad: Vec<String> = value["network"]["allow"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|v| !v.as_str().is_some_and(is_domain))
            .map(Value::to_string)
            .collect();
        if !bad.is_empty() {
            r.fail(
                &file,
                format!(
                    "these network.allow entries are not domains: {}",
                    bad.join(" ")
                ),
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
        assert_eq!(
            jq_merge(&a, &b),
            json!({ "a": { "b": null, "c": 2 }, "d": { "e": 1 } })
        );
        assert_eq!(
            strip(&json!({ "a": null, "b": {}, "c": { "d": null }, "e": 1 })),
            json!({ "b": {}, "e": 1 })
        );
    }

    #[test]
    fn turns_stack_toml_into_prefs() {
        let stack = json!({ "ui": { "theme": "auto", "reduced_motion": true }, "privacy": { "share": false },
            "skills": { "off": ["x"] }, "network": { "allow": ["a.com"], "local": true } });
        let claude = prefs_from(&stack, "claude");
        assert_eq!(claude["theme"], "auto");
        assert_eq!(claude["skillOverrides"], json!({ "x": "off" }));
        assert_eq!(
            claude["sandbox"]["network"]["allowedDomains"],
            json!(["a.com"])
        );
        assert_eq!(claude["env"]["DISABLE_TELEMETRY"], "1");
        let codex = prefs_from(&stack, "codex");
        assert_eq!(codex["desktop"]["appearanceTheme"], "system");
        assert_eq!(codex["desktop"]["reduced-motion-preference"], "on");
        assert_eq!(
            codex["features"]["network_proxy"]["domains"],
            json!({ "a.com": "allow" })
        );
        assert_eq!(
            codex["skills"]["config"],
            json!([{ "name": "x", "enabled": false }])
        );
        assert_eq!(codex["analytics"]["enabled"], false);
    }
}
