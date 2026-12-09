use super::*;

pub fn skill_paths(text: &str) -> impl Iterator<Item = &str> {
    text.match_indices("/SKILL.md").filter_map(|(at, _)| {
        let before = &text[..at];
        let quote = text[at + "/SKILL.md".len()..].chars().next().filter(|c| "\"'".contains(*c));
        let absolute = |i: usize| before[i + 1..].starts_with('/') || before[i + 1..].starts_with("~/");
        let opens = |i: usize| absolute(i) || before[..i].chars().next_back().is_none_or(|c| c.is_whitespace() || "=(".contains(c));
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
    let paths = command.iter().enumerate().flat_map(|(i, a)| match a.strip_suffix("/SKILL.md").filter(|_| !script(i)) {
        Some(path) => vec![path],
        None => skill_paths(a).collect(),
    });
    let mut names: Vec<String> = paths.map(|p| skill_key(p, home.as_deref(), cwd.as_deref())).collect();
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
