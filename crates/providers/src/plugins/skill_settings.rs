use super::*;

pub fn opencode_path(dir: &Path) -> PathBuf {
    let path = dir.join("opencode.json");
    if path.exists() || !dir.join("opencode.jsonc").exists() { path } else { dir.join("opencode.jsonc") }
}

pub fn plain_json(text: &str) -> Result<String, String> {
    let mut bytes = text.as_bytes().to_vec();
    let mut i = 0;
    let mut comma = None;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                comma = None;
                i += 1;
                while i < bytes.len() && bytes[i] != b'"' {
                    if bytes[i] == b'\\' {
                        i += 1;
                    }
                    i += 1;
                }
            }
            b'/' if matches!(bytes.get(i + 1), Some(b'/' | b'*')) => {
                let start = i;
                let line = bytes[i + 1] == b'/';
                i += 2;
                if line {
                    while i < bytes.len() && bytes[i] != b'\n' {
                        i += 1;
                    }
                } else {
                    let end = bytes[i..].windows(2).position(|s| s == b"*/").ok_or("unfinished comment")?;
                    i += end + 2;
                }
                bytes[start..i].fill(b' ');
                continue;
            }
            b',' => comma = Some(i),
            b'}' | b']' => {
                if let Some(at) = comma.take() {
                    bytes[at] = b' ';
                }
            }
            c if c.is_ascii_whitespace() => {}
            _ => comma = None,
        }
        i += 1;
    }
    String::from_utf8(bytes).map_err(|e| e.to_string())
}

fn glob(pattern: &str, value: &str) -> bool {
    let mut matched = vec![false; value.len() + 1];
    matched[0] = true;
    for c in pattern.bytes() {
        if c == b'*' {
            for i in 1..matched.len() {
                matched[i] |= matched[i - 1];
            }
        } else {
            for (i, b) in value.bytes().enumerate().rev() {
                matched[i + 1] = matched[i] && (c == b'?' || c == b);
            }
            matched[0] = false;
        }
    }
    matched[value.len()]
}

pub fn permission(rules: &Value, name: &str) -> Option<bool> {
    rules.as_array()?.iter().rev().find_map(|rule| {
        let action = rule["action"].as_str()?;
        let resource = rule["resource"].as_str().unwrap_or("*");
        (matches!(action, "skill" | "*") && glob(resource, name)).then(|| rule["effect"] != "deny")
    })
}

pub fn pi_excludes(home: &Path, base: &Path, rule: &str, path: &Path) -> bool {
    let path = if path.ends_with("SKILL.md") { path.parent().unwrap_or(path) } else { path };
    if let Some(raw) = rule.strip_prefix('-') {
        let item = expand(home, base, raw);
        let folder = if item.ends_with("SKILL.md") { item.parent().unwrap_or(&item) } else { &item };
        return path == folder || real(path) == real(folder);
    }
    let Some(pattern) = rule.strip_prefix('!') else { return false };
    let full = expand(home, base, pattern);
    [path, path.join("SKILL.md").as_path()].iter().any(|p| {
        glob(&full.to_string_lossy(), &p.to_string_lossy())
            || glob(pattern, &p.to_string_lossy())
            || p.file_name().is_some_and(|s| glob(pattern, &s.to_string_lossy()))
    })
}

pub fn skill_config(agent: &str, base: &Path, project: bool) -> Value {
    match agent {
        "copilot" | "vscode" if project => {
            let mut disabled = Vec::new();
            for file in ["settings.json", "settings.local.json"] {
                let value = read_json(&base.join(".github/copilot").join(file));
                disabled.extend(strings(&value["disabledSkills"]).map(String::from));
            }
            json!({"disabledSkills":disabled})
        }
        "copilot" | "vscode" => read_json(&base.join(".copilot/settings.json")),
        "grok" => read_toml(&base.join(".grok/config.toml")),
        "antigravity" => {
            read_json(&base.join(if project { ".agents/skills.json" } else { ".gemini/config/skills.json" }))
        }
        "pi" => read_json(&base.join(if project { ".pi/settings.json" } else { ".pi/agent/settings.json" })),
        "opencode" => {
            let root = if project { base.to_owned() } else { base.join(".config/opencode") };
            let file = opencode_path(&root);
            if file.ends_with("opencode.jsonc") {
                read_config(&file)
                    .ok()
                    .and_then(|t| serde_json::from_str(&plain_json(&t).ok()?).ok())
                    .unwrap_or_default()
            } else {
                read_json(&file)
            }
        }
        _ => Value::Null,
    }
}

pub fn skill_note(agent: &str) -> Option<&'static str> {
    match agent {
        "codex" => Some("Codex cannot turn a skill off in one project."),
        "cursor" => Some("Cursor has no setting that turns a skill off."),
        "grok" => Some("Grok Build can turn a skill off only on the whole computer."),
        _ => None,
    }
}

pub fn trusts_project(agent: &str, home: &Path, dir: &Path) -> bool {
    match agent {
        "grok" => grok_trusted(home, dir),
        "pi" => {
            let trust = read_json(&home.join(".pi/agent/trust.json"));
            real(dir)
                .ancestors()
                .find_map(|d| trust[d.to_str()?].as_bool())
                .unwrap_or_else(|| skill_config(agent, home, false)["defaultProjectTrust"] == "always")
        }
        _ => true,
    }
}
