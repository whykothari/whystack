use super::*;

pub fn copilot_reads(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    if line.contains("\"tool.execution_start\"")
        && let Ok(record) = serde_json::from_str::<Value>(line)
        && record["type"] == "tool.execution_start"
    {
        let args = &record["data"]["arguments"];
        let decoded = args.as_str().and_then(|text| serde_json::from_str::<Value>(text).ok());
        json_paths(decoded.as_ref().unwrap_or(args), "", &mut out);
    }
    out
}

fn json_paths(value: &Value, key: &str, out: &mut Vec<String>) {
    let key = key.to_ascii_lowercase();
    match value {
        Value::Object(map) => map.iter().for_each(|(k, v)| json_paths(v, k, out)),
        Value::Array(list) => list.iter().for_each(|v| json_paths(v, &key, out)),
        Value::String(text) if key.contains("command") => out.extend(script_paths(text)),
        Value::String(text) if key.contains("path") => out.extend(text.strip_suffix("/SKILL.md").map(str::to_string)),
        _ => {}
    }
}

fn word_path(word: &str) -> Option<&str> {
    let path = word.strip_suffix("/SKILL.md")?;
    Some(path.split_once('=').filter(|_| path.starts_with('-')).map_or(path, |(_, p)| p))
}

fn shell_script(command: &[&str], mut at: usize) -> Option<usize> {
    let mut script = false;
    while let Some(word) = command.get(at).filter(|w| w.starts_with(['-', '+']) && w.len() > 1) {
        script |= word.starts_with('-') && !word.starts_with("--") && word.contains('c');
        at += if ["-o", "+o", "-O", "+O", "--rcfile", "--init-file"].contains(word) { 2 } else { 1 };
    }
    script.then_some(at)
}

fn command_paths(words: &[&str]) -> Vec<String> {
    let shell = |p: &str| ["sh", "bash", "zsh", "dash", "ksh", "fish"].contains(&p.rsplit('/').next().unwrap_or(p));
    let script = (0..words.len()).filter(|j| shell(words[*j])).find_map(|j| shell_script(words, j + 1));
    words
        .iter()
        .enumerate()
        .flat_map(|(i, w)| {
            if Some(i) == script { script_paths(w) } else { word_path(w).map(str::to_string).into_iter().collect() }
        })
        .collect()
}

fn script_paths(script: &str) -> Vec<String> {
    let mut base: Option<PathBuf> = None;
    let mut out = Vec::new();
    for command in shell_commands(script) {
        let words: Vec<&str> = command.iter().map(String::as_str).collect();
        if words[0] == "cd" {
            let to = words.get(1).copied().unwrap_or("~");
            base = Some(base.map_or_else(|| PathBuf::from(to), |b| b.join(to)));
            continue;
        }
        out.extend(command_paths(&words).into_iter().map(|p| match &base {
            Some(b) if !p.starts_with('/') && !p.starts_with("~/") => b.join(&p).to_string_lossy().into_owned(),
            _ => p,
        }));
    }
    out
}

pub fn file_url_path(url: &str) -> PathBuf {
    let raw = url.strip_prefix("file://").unwrap_or(url).as_bytes();
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        let hex = raw
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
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
    if !line.contains("\"type\":\"item_completed\"") || !line.contains("\"type\":\"CommandExecution\"") {
        return Vec::new();
    }
    let Ok(record) = serde_json::from_str::<Value>(line) else {
        return Vec::new();
    };
    let item = &record["payload"]["item"];
    if item["type"] != "CommandExecution" {
        return Vec::new();
    }
    let command: Vec<&str> = item["command"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let home = home();
    let cwd = item["cwd"].as_str().map(file_url_path);
    let mut names: Vec<String> =
        command_paths(&command).iter().map(|p| skill_key(p, home.as_deref(), cwd.as_deref())).collect();
    names.sort();
    names.dedup();
    names
}
