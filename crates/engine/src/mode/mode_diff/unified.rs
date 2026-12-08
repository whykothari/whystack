use super::*;

pub fn unified(seen: &Seen, old: Option<&str>, new: Option<&str>) -> (String, usize, usize) {
    let a: Vec<&str> = old.unwrap_or("").lines().collect();
    let b: Vec<&str> = new.unwrap_or("").lines().collect();
    let ops = ops(&a, &b);
    let mut out = format!(
        "--- {}\n+++ {}\n",
        if old.is_some() {
            seen.old_name.as_str()
        } else {
            "/dev/null"
        },
        if new.is_some() {
            seen.new_name.as_str()
        } else {
            "/dev/null"
        },
    );
    let changed: Vec<usize> = (0..ops.len()).filter(|&i| ops[i].0 != ' ').collect();
    let count = |part: &[(char, &str)], not: char| part.iter().filter(|(c, _)| *c != not).count();
    let (mut done, mut old_before, mut new_before) = (0, 0, 0);
    let mut k = 0;
    while k < changed.len() {
        let start = changed[k].saturating_sub(seen.context);
        let mut last = changed[k];
        while k + 1 < changed.len() && changed[k + 1] <= last + 2 * seen.context + 1 {
            k += 1;
            last = changed[k];
        }
        let end = (last + seen.context + 1).min(ops.len());
        let part = &ops[start..end];
        old_before += count(&ops[done..start], '+');
        new_before += count(&ops[done..start], '-');
        let (old_len, new_len) = (count(part, '+'), count(part, '-'));
        out.push_str(&format!(
            "@@ -{} +{} @@\n",
            span(old_before, old_len),
            span(new_before, new_len),
        ));
        old_before += old_len;
        new_before += new_len;
        done = end;
        for (c, line) in part {
            out.push(*c);
            out.push_str(line);
            out.push('\n');
        }
        k += 1;
    }
    let added = ops.iter().filter(|(c, _)| *c == '+').count();
    let removed = ops.iter().filter(|(c, _)| *c == '-').count();
    (out, added, removed)
}

pub fn changes(before: &[Seen], after: &[Seen]) -> Vec<Value> {
    let mut paths: Vec<&str> = before.iter().map(|s| s.path.as_str()).collect();
    for s in after {
        if !paths.contains(&s.path.as_str()) {
            paths.push(&s.path);
        }
    }
    paths
        .into_iter()
        .filter_map(|path| {
            let b = before.iter().find(|s| s.path == path);
            let a = after.iter().find(|s| s.path == path);
            let old = b.and_then(|s| s.text.as_deref());
            let new = a.and_then(|s| s.text.as_deref());
            if old == new {
                return None;
            }
            let (diff, added, removed) = unified(b.or(a)?, old, new);
            if old.is_some() && new.is_some() && added + removed == 0 {
                return None;
            }
            let status = match (old, new) {
                (None, _) => "new",
                (_, None) => "deleted",
                _ => "changed",
            };
            Some(json!({ "path": path, "status": status, "added": added, "removed": removed, "diff": diff }))
        })
        .collect()
}

pub fn record(
    project: &Path,
    seen: Option<&str>,
    run: impl FnOnce() -> Result<String, String>,
) -> Result<String, String> {
    let before = snapshot(project);
    let result = run()?;
    let found = changes(&before, &snapshot(project));
    let mut value: Value = serde_json::from_str(&result).map_err(|e| e.to_string())?;
    value["changed"] = json!(found.len());
    if seen.is_some_and(|s| s != stamp(&found)) {
        value["differs"] = json!(true);
    }
    if !found.is_empty() {
        let key = short(project);
        let at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        last.retain(|(k, _)| *k != key);
        if last.len() >= MAX_PROJECTS {
            last.remove(0);
        }
        last.push((key, json!({ "at": at, "changes": found })));
    }
    Ok(value.to_string())
}

pub fn preview(
    project: &Path,
    run: impl FnOnce() -> Result<(String, String), String>,
) -> Result<String, String> {
    let (found, output) = preview_changes(project, run)?;
    let stamp = stamp(&found);
    Ok(json!({ "changes": found, "output": output, "stamp": stamp }).to_string())
}

pub const STALE: &str = "Apply stopped and changed nothing: the files changed after the preview, so Apply would make \
                         a different change. Press Full diff to see the new change.";

pub fn same_as_preview(
    project: &Path,
    seen: &str,
    run: impl FnOnce() -> Result<(String, String), String>,
) -> Result<bool, String> {
    let (found, _) = preview_changes(project, run)?;
    Ok(stamp(&found) == seen)
}

pub fn stamp(found: &[Value]) -> String {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    Value::Array(found.to_vec()).to_string().hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

pub fn preview_changes(
    project: &Path,
    run: impl FnOnce() -> Result<(String, String), String>,
) -> Result<(Vec<Value>, String), String> {
    let before = snapshot(project);
    let (lines, output) = run()?;
    let mut texts: HashMap<PathBuf, Option<String>> = HashMap::new();
    for line in lines.lines().filter(|l| !l.trim().is_empty()) {
        let value: Value = serde_json::from_str(line)
            .map_err(|e| format!("whystack mode --dry-run printed a line that is not JSON: {e}"))?;
        let path = value["path"]
            .as_str()
            .ok_or("whystack mode --dry-run printed a line with no path")?;
        texts.insert(
            real(Path::new(path)),
            value["text"].as_str().map(str::to_string),
        );
    }
    let after = snapshot_with(project, &|path| match texts.get(&real(path)) {
        Some(text) => text.clone(),
        None => fs::read_to_string(path).ok(),
    });
    Ok((changes(&before, &after), output))
}

pub fn real(path: &Path) -> PathBuf {
    let mut rest = Vec::new();
    let mut at = path;
    loop {
        if let Ok(found) = fs::canonicalize(at) {
            return rest.iter().rev().fold(found, |p, part| p.join(part));
        }
        match (at.parent(), at.file_name()) {
            (Some(parent), Some(name)) => {
                rest.push(name.to_os_string());
                at = parent;
            }
            _ => return path.to_path_buf(),
        }
    }
}

pub fn changes_json(dir: &str) -> Result<String, String> {
    let key = short(&whystack_projects::workspace::allowed(dir)?);
    let last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    Ok(last
        .iter()
        .find(|(k, _)| *k == key)
        .map_or_else(|| json!({ "changes": [] }), |(_, v)| v.clone())
        .to_string())
}

pub fn files_json(dir: &str) -> Result<String, String> {
    let root = whystack_projects::workspace::allowed(dir)?;
    let mut files: Vec<Value> = PROJECT_FILES
        .iter()
        .map(|rel| json!({ "path": rel, "exists": root.join(rel).is_file(), "off": *rel == COPILOT }))
        .collect();
    let codex = home().map(|h| h.join(".codex/config.toml"));
    let text = codex
        .as_deref()
        .and_then(|f| fs::read_to_string(f).ok())
        .unwrap_or_default();
    if !text.contains(&format!("[projects.\"{}\"]", root.display())) {
        files.push(
            json!({ "path": "~/.codex/config.toml", "exists": codex.is_some_and(|f| f.is_file()) }),
        );
    }
    if let Some((file, name)) = cursor_file(&root) {
        files.push(json!({ "path": name, "exists": file.is_file(), "off": true }));
    }
    files.push(json!({ "path": "~/.claude.json", "exists": claude_file().is_some_and(|f| f.is_file()), "mcp": true }));
    let off: Vec<String> = fs::read_to_string(root.join(".whystack/config.toml"))
        .ok()
        .and_then(|t| toml::from_str::<toml::Table>(&t).ok())
        .and_then(|t| t.get("mcp_off").and_then(toml::Value::as_array).cloned())
        .unwrap_or_default()
        .iter()
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect();
    Ok(json!({ "files": files, "mcpOff": off }).to_string())
}
