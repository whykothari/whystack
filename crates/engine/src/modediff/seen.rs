use super::*;

pub const PROJECT_FILES: [&str; 7] = [
    ".whystack/config.toml",
    ".claude/settings.local.json",
    ".codex/config.toml",
    COPILOT,
    ".github/mcp.json",
    ".cursor/mcp.json",
    ".agents/mcp_config.json",
];
pub const SECRET_KEYS: [&str; 4] = ["env", "headers", "http_headers", "env_http_headers"];
pub const COPILOT: &str = ".github/copilot/settings.local.json";
pub const CONTEXT: usize = 3;
pub const MAX_CELLS: usize = 4_000_000;
pub const MAX_PROJECTS: usize = 50;

pub static LAST: Mutex<Vec<(String, Value)>> = Mutex::new(Vec::new());

pub struct Seen {
    pub old_name: String,
    pub new_name: String,
    pub path: String,
    pub text: Option<String>,
    pub context: usize,
}

pub fn snapshot(project: &Path) -> Vec<Seen> {
    snapshot_with(project, &|path| fs::read_to_string(path).ok())
}

pub fn snapshot_with(project: &Path, read: &dyn Fn(&Path) -> Option<String>) -> Vec<Seen> {
    let mut seen: Vec<Seen> = PROJECT_FILES
        .iter()
        .map(|rel| Seen {
            old_name: format!("a/{rel}"),
            new_name: format!("b/{rel}"),
            path: rel.to_string(),
            text: read(&project.join(rel)).map(|t| hide_in_text(rel, &t)),
            context: CONTEXT,
        })
        .collect();
    let home_file = |path: &str, text: Option<String>| Seen {
        old_name: path.to_string(),
        new_name: path.to_string(),
        path: path.to_string(),
        text,
        context: 0,
    };
    if let Some(h) = home() {
        seen.push(home_file(
            "~/.codex/config.toml",
            read(&h.join(".codex/config.toml")).map(|t| hide_in_text("config.toml", &t)),
        ));
        seen.push(home_file(
            "~/.claude/settings.json",
            read(&h.join(".claude/settings.json")).map(|t| hide_in_text("settings.json", &t)),
        ));
    }
    if let Some((file, name)) = cursor_file(project) {
        seen.push(home_file(&name, read(&file)));
    }
    seen.push(home_file(
        "~/.claude.json (MCP servers of this project)",
        claude_servers(project, read),
    ));
    seen
}

pub fn cursor_file(project: &Path) -> Option<(PathBuf, String)> {
    let (base, shown) = match std::env::var_os("CURSOR_DATA_DIR") {
        Some(d) => (PathBuf::from(&d), PathBuf::from(d).display().to_string()),
        None => (home()?.join(".cursor"), "~/.cursor".to_string()),
    };
    if !base.is_dir() {
        return None;
    }
    let rel = format!(
        "projects/{}/mcp-disabled.json",
        cursor_slug(&project.display().to_string())
    );
    Some((base.join(&rel), format!("{shown}/{rel}")))
}

pub fn cursor_slug(path: &str) -> String {
    let mut out = String::new();
    for c in path.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

pub fn claude_file() -> Option<PathBuf> {
    std::env::var_os("CLAUDE_CONFIG_DIR")
        .map(PathBuf::from)
        .or_else(home)
        .map(|d| d.join(".claude.json"))
}

pub fn claude_servers(project: &Path, read: &dyn Fn(&Path) -> Option<String>) -> Option<String> {
    let value: Value = serde_json::from_str(&read(&claude_file()?)?).ok()?;
    let entry = value.get("projects")?.get(project.to_str()?)?;
    let mut out = serde_json::Map::new();
    if let Some(servers) = entry
        .get("mcpServers")
        .filter(|v| v.as_object().is_some_and(|o| !o.is_empty()))
    {
        let mut servers = servers.clone();
        hide_secrets(&mut servers);
        out.insert("mcpServers".into(), servers);
    }
    if let Some(off) = entry
        .get("disabledMcpServers")
        .filter(|v| v.as_array().is_some_and(|a| !a.is_empty()))
    {
        out.insert("disabledMcpServers".into(), off.clone());
    }
    if out.is_empty() {
        return None;
    }
    serde_json::to_string_pretty(&Value::Object(out)).ok()
}

pub fn hide_in_text(path: &str, text: &str) -> String {
    if path.ends_with(".toml") {
        hide_toml(text)
    } else if path.ends_with(".json") {
        hide_json(text)
    } else {
        text.to_string()
    }
}

pub fn line_end(line: &str) -> &str {
    if line.ends_with('\n') { "\n" } else { "" }
}

pub fn hide_toml(text: &str) -> String {
    let mut out = String::new();
    let (mut secret, mut server) = (false, false);
    for line in text.split_inclusive('\n') {
        let t = line.trim_start();
        let indent = &line[..line.len() - t.len()];
        if t.starts_with('[') {
            let name = t.trim_start_matches('[').split(']').next().unwrap_or("");
            let parts: Vec<&str> = name
                .split('.')
                .map(|p| p.trim().trim_matches('"').trim_matches('\''))
                .collect();
            let at = parts.iter().position(|p| *p == "mcp_servers");
            server = at.is_some_and(|i| parts.len() == i + 2);
            secret =
                at.is_some_and(|i| parts.len() == i + 3 && SECRET_KEYS.contains(&parts[i + 2]));
            out.push_str(line);
            continue;
        }
        let key = t.split('=').next().unwrap_or("").trim();
        let first = key.split('.').next().unwrap_or("").trim().trim_matches('"');
        let hide = t.contains('=')
            && !t.starts_with('#')
            && (secret || (server && SECRET_KEYS.contains(&first)));
        if !hide {
            out.push_str(&hide_line_with_secret(indent, t, line));
        } else if secret || key.contains('.') {
            out.push_str(&format!("{indent}{key} = \"(hidden)\"{}", line_end(line)));
        } else {
            out.push_str(&format!("{indent}{key} = {{ (hidden) }}{}", line_end(line)));
        }
    }
    out
}

pub fn hide_json(text: &str) -> String {
    let mut out = String::new();
    let mut depth = 0usize;
    for line in text.split_inclusive('\n') {
        let t = line.trim_start();
        let indent = &line[..line.len() - t.len()];
        let comma = if t.trim_end().ends_with(',') { "," } else { "" };
        let (opens, closes) = (line.matches('{').count(), line.matches('}').count());
        if depth > 0 {
            match t.split_once(':').filter(|_| t.starts_with('"')) {
                Some((key, _)) => out.push_str(&format!(
                    "{indent}{key}: \"(hidden)\"{comma}{}",
                    line_end(line)
                )),
                None => out.push_str(line),
            }
            depth = (depth + opens).saturating_sub(closes);
            continue;
        }
        let key = t.split(':').next().unwrap_or("").trim().trim_matches('"');
        if !(t.starts_with('"') && SECRET_KEYS.contains(&key) && t.contains('{')) {
            out.push_str(&hide_line_with_secret(indent, t, line));
        } else if opens > closes {
            out.push_str(line);
            depth = opens - closes;
        } else {
            out.push_str(&format!(
                "{indent}\"{key}\": {{ (hidden) }}{comma}{}",
                line_end(line)
            ));
        }
    }
    out
}

pub fn hide_line_with_secret(indent: &str, t: &str, line: &str) -> String {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let own = usize::from(t.starts_with('"'));
    let names_secret = SECRET_KEYS.iter().any(|k| {
        t.match_indices(k).any(|(i, _)| {
            let rest = &t[i + k.len()..];
            i != own
                && !t[..i].ends_with(word)
                && !rest.starts_with(word)
                && rest
                    .trim_start_matches('"')
                    .trim_start()
                    .starts_with([':', '=', '.'])
        })
    });
    if names_secret {
        format!(
            "{indent}(hidden: an env or header value is on this line){}",
            line_end(line)
        )
    } else {
        line.to_string()
    }
}

pub fn hide_secrets(servers: &mut Value) {
    for server in servers
        .as_object_mut()
        .into_iter()
        .flat_map(|o| o.values_mut())
    {
        for key in ["env", "headers"] {
            if let Some(map) = server.get_mut(key).and_then(Value::as_object_mut) {
                for v in map.values_mut() {
                    *v = json!("(hidden)");
                }
            }
        }
    }
}

pub fn ops<'a>(old: &[&'a str], new: &[&'a str]) -> Vec<(char, &'a str)> {
    let head = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let tail = old[head..]
        .iter()
        .rev()
        .zip(new[head..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let mut out: Vec<(char, &str)> = old[..head].iter().map(|l| (' ', *l)).collect();
    out.extend(middle(
        &old[head..old.len() - tail],
        &new[head..new.len() - tail],
    ));
    out.extend(old[old.len() - tail..].iter().map(|l| (' ', *l)));
    out
}

pub fn middle<'a>(old: &[&'a str], new: &[&'a str]) -> Vec<(char, &'a str)> {
    let (n, m) = (old.len(), new.len());
    if n.saturating_mul(m) > MAX_CELLS {
        return old
            .iter()
            .map(|l| ('-', *l))
            .chain(new.iter().map(|l| ('+', *l)))
            .collect();
    }
    let w = m + 1;
    let mut common = vec![0u32; (n + 1) * w];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            common[i * w + j] = if old[i] == new[j] {
                common[(i + 1) * w + j + 1] + 1
            } else {
                common[(i + 1) * w + j].max(common[i * w + j + 1])
            };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    while i < n && j < m {
        if old[i] == new[j] {
            out.push((' ', old[i]));
            i += 1;
            j += 1;
        } else if common[(i + 1) * w + j] >= common[i * w + j + 1] {
            out.push(('-', old[i]));
            i += 1;
        } else {
            out.push(('+', new[j]));
            j += 1;
        }
    }
    out.extend(old[i..].iter().map(|l| ('-', *l)));
    out.extend(new[j..].iter().map(|l| ('+', *l)));
    out
}

pub fn span(start: usize, len: usize) -> String {
    match len {
        0 => format!("{start},0"),
        1 => format!("{}", start + 1),
        _ => format!("{},{len}", start + 1),
    }
}
