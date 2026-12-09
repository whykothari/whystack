use super::*;

pub fn skill_paths(text: &str) -> impl Iterator<Item = &str> {
    text.match_indices("/SKILL.md").filter_map(|(at, _)| {
        let before = &text[..at];
        let quote = text[at + "/SKILL.md".len()..].chars().next().filter(|c| "\"'".contains(*c));
        let opens = |i: usize| before[..i].chars().next_back().is_none_or(|c| c.is_whitespace() || "=(".contains(c));
        let quoted = quote.and_then(|q| before.rfind(q)).filter(|i| opens(*i)).map(|i| i + 1);
        let from = quoted.unwrap_or_else(|| {
            before
                .char_indices()
                .rev()
                .find(|(_, c)| c.is_whitespace() || "\"'`=(".contains(*c))
                .map_or(0, |(i, c)| i + c.len_utf8())
        });
        let skills = before.rfind("skills/")?;
        let name = &before[skills + "skills/".len()..];
        (skills >= from && !name.is_empty() && !name.contains('/')).then_some(&before[from..])
    })
}

pub fn copilot_reads(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    match serde_json::from_str::<Value>(line) {
        Ok(value) => json_paths(&value, "", &mut out),
        Err(_) => out.extend(skill_paths(line).map(str::to_string)),
    }
    out
}

fn json_paths(value: &Value, key: &str, out: &mut Vec<String>) {
    match value {
        Value::Object(map) => map.iter().for_each(|(k, v)| json_paths(v, k, out)),
        Value::Array(list) => list.iter().for_each(|v| json_paths(v, key, out)),
        Value::String(text) => match serde_json::from_str::<Value>(text).ok().filter(|v| v.is_object() || v.is_array()) {
            Some(inner) => json_paths(&inner, key, out),
            None if key.to_ascii_lowercase().contains("command") => out.extend(script_paths(text)),
            None => match text.strip_suffix("/SKILL.md").filter(|_| key.to_ascii_lowercase().contains("path")) {
                Some(path) => out.push(path.to_string()),
                None => out.extend(skill_paths(text).map(str::to_string)),
            },
        },
        _ => {}
    }
}

fn word_path(word: &str) -> Option<&str> {
    let path = word.strip_suffix("/SKILL.md")?;
    Some(path.split_once('=').filter(|_| path.starts_with('-')).map_or(path, |(_, p)| p))
}

fn script_paths(script: &str) -> Vec<String> {
    shell_commands(script).iter().flatten().filter_map(|w| word_path(w)).map(str::to_string).collect()
}

pub fn file_url_path(url: &str) -> PathBuf {
    let raw = url.strip_prefix("file://").unwrap_or(url).as_bytes();
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        let hex = raw.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
        match (raw[i], hex) {
            (b'%', Some(b)) => {
                out.push(b);
                i += 3;
            }
            (b, _) => {
                out.push(b);
                i += 1;
            }
        }
    }
    PathBuf::from(String::from_utf8_lossy(&out).into_owned())
}

pub fn skill_key(path: &str, home: Option<&Path>, cwd: Option<&Path>) -> String {
    let full = match (path.strip_prefix("~/"), home, cwd) {
        (Some(rest), Some(home), _) => home.join(rest),
        (None, _, Some(cwd)) if !path.starts_with('/') => cwd.join(path),
        (None, _, None) if !path.starts_with('/') => return path.to_string(),
        _ => PathBuf::from(path),
    };
    fs::canonicalize(&full).unwrap_or(full).to_string_lossy().into_owned()
}

pub fn codex_reads(line: &str) -> Vec<String> {
    if !line.contains("\"type\":\"item_completed\"")
        || !line.contains("\"type\":\"CommandExecution\"")
    {
        return Vec::new();
    }
    let Ok(record) = serde_json::from_str::<serde_json::Value>(line) else {
        return Vec::new();
    };
    let item = &record["payload"]["item"];
    if item["type"] != "CommandExecution" {
        return Vec::new();
    }
    let command: Vec<&str> = item["command"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|part| part.as_str())
        .collect();
    let home = home();
    let cwd = item["cwd"].as_str().map(file_url_path);
    let shell = |p: &str| ["sh", "bash", "zsh", "dash", "ksh", "fish"].contains(&p.rsplit('/').next().unwrap_or(p));
    let scripts: Vec<usize> = (0..command.len()).filter(|j| shell(command[*j])).filter_map(|j| shell_script(&command, j + 1)).collect();
    let script = |i: usize| scripts.contains(&i);
    let paths = command.iter().enumerate().flat_map(|(i, a)| if script(i) { script_paths(a) } else { word_path(a).map(str::to_string).into_iter().collect() });
    let mut names: Vec<String> = paths.map(|p| skill_key(&p, home.as_deref(), cwd.as_deref())).collect();
    names.sort();
    names.dedup();
    names
}

fn shell_script(command: &[&str], mut at: usize) -> Option<usize> {
    let mut script = false;
    while let Some(word) = command.get(at).filter(|w| w.starts_with(['-', '+']) && w.len() > 1) {
        script |= word.starts_with('-') && !word.starts_with("--") && word.contains('c');
        at += if ["-o", "+o", "-O", "+O", "--rcfile", "--init-file"].contains(word) { 2 } else { 1 };
    }
    script.then_some(at)
}
