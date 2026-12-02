use super::*;

pub fn jq_merge(left: &Value, right: &Value) -> Value {
    match (left, right) {
        (Value::Object(a), Value::Object(b)) => {
            let mut out = a.clone();
            for (k, v) in b {
                let merged = match out.get(k) {
                    Some(old) => jq_merge(old, v),
                    None => v.clone(),
                };
                out.insert(k.clone(), merged);
            }
            Value::Object(out)
        }
        _ => right.clone(),
    }
}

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
