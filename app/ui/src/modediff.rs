//! The changes that one run of whystack mode makes, as a git-style diff. Before the run the app reads each file that
//! whystack mode can write, and after the run it reads them again. The project page shows the last diff of a project.
//! The app keeps the diffs in memory only, so a restart clears them. A preview diffs the files now with the text that
//! `whystack mode --dry-run` prints, so the Apply page shows the diff before anything changes.

use crate::setup::{home, short};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// The files in the project that whystack mode writes.
const PROJECT_FILES: [&str; 4] = [
    ".whystack/config.toml",
    ".claude/settings.local.json",
    ".codex/config.toml",
    COPILOT,
];
/// The keys of an MCP server that can hold a token: Claude's env and headers, and Codex's env and HTTP headers.
const SECRET_KEYS: [&str; 4] = ["env", "headers", "http_headers", "env_http_headers"];
/// Copilot CLI's file, which whystack mode writes only for the MCP servers that a project leaves off.
const COPILOT: &str = ".github/copilot/settings.local.json";
/// Lines of context around a change. A file in home gets none, so its diff shows only the lines that whystack wrote.
const CONTEXT: usize = 3;
/// Above this many cells the line match takes too long, so the diff shows all old lines out and all new lines in.
const MAX_CELLS: usize = 4_000_000;
/// The number of projects whose last diff the app keeps.
const MAX_PROJECTS: usize = 50;

static LAST: Mutex<Vec<(String, Value)>> = Mutex::new(Vec::new());

struct Seen {
    /// The name in the diff header: a/<path> and b/<path> for a project file, the ~ path for a file in home.
    old_name: String,
    new_name: String,
    path: String,
    text: Option<String>,
    context: usize,
}

fn snapshot(project: &Path) -> Vec<Seen> {
    snapshot_with(project, &|path| fs::read_to_string(path).ok())
}

/// The files that whystack mode can write, with the text that `read` gives for each path.
fn snapshot_with(project: &Path, read: &dyn Fn(&Path) -> Option<String>) -> Vec<Seen> {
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
        // whystack mode writes it only when it installs the missing plugins of a mode, turned off on the computer.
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

/// The file where the Cursor CLI keeps the MCP servers that it leaves off in the project, and its ~ name. None when
/// Cursor has no data folder, since whystack mode then writes no file.
fn cursor_file(project: &Path) -> Option<(PathBuf, String)> {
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

/// The Cursor CLI names a project folder after its path: each run of other characters becomes one dash.
fn cursor_slug(path: &str) -> String {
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

fn claude_file() -> Option<PathBuf> {
    std::env::var_os("CLAUDE_CONFIG_DIR")
        .map(PathBuf::from)
        .or_else(home)
        .map(|d| d.join(".claude.json"))
}

/// The local MCP servers of the project in ~/.claude.json, with each env and header value hidden, and the servers
/// that Claude leaves off there.
fn claude_servers(project: &Path, read: &dyn Fn(&Path) -> Option<String>) -> Option<String> {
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

/// A file with the value of each MCP server key that can hold a token hidden, line by line, so the diff keeps the
/// lines of the file. TOML: a [mcp_servers.<name>.env] table, or an env = { ... } line in [mcp_servers.<name>], at
/// any depth such as [codex.mcp_servers.<name>]. JSON: an "env" or "headers" object, at any depth.
fn hide_in_text(path: &str, text: &str) -> String {
    if path.ends_with(".toml") {
        hide_toml(text)
    } else if path.ends_with(".json") {
        hide_json(text)
    } else {
        text.to_string()
    }
}

/// The line end of a line from split_inclusive, so a line that is changed keeps it.
fn line_end(line: &str) -> &str {
    if line.ends_with('\n') { "\n" } else { "" }
}

fn hide_toml(text: &str) -> String {
    let mut out = String::new();
    // In a table of secret values, each value hides. In a server table, only a secret key hides.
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

fn hide_json(text: &str) -> String {
    let mut out = String::new();
    // The depth of braces inside a secret object, or 0 outside one.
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

/// A line that names a secret key after its start, such as a whole server on one line, or minified JSON. The hiding
/// above reads one key per line and cannot find where such a value ends, so the whole line hides.
fn hide_line_with_secret(indent: &str, t: &str, line: &str) -> String {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    // The key at the start of the line is the line's own key, and the format rules above decide about it.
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

/// An env value or a header can hold a key, so the diff never shows one.
fn hide_secrets(servers: &mut Value) {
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

/// Each line as kept (' '), taken out ('-'), or put in ('+'), from the longest run of lines that the two have in common.
/// The lines that both start with and end with stay out of the table, so a small change in a long file costs only the
/// lines that differ.
fn ops<'a>(old: &[&'a str], new: &[&'a str]) -> Vec<(char, &'a str)> {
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

fn middle<'a>(old: &[&'a str], new: &[&'a str]) -> Vec<(char, &'a str)> {
    let (n, m) = (old.len(), new.len());
    if n.saturating_mul(m) > MAX_CELLS {
        return old
            .iter()
            .map(|l| ('-', *l))
            .chain(new.iter().map(|l| ('+', *l)))
            .collect();
    }
    // common[i * w + j]: the length of the longest common run of old[i..] and new[j..].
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

/// The start and length of a hunk side, as git writes them: 1-based, with the length left out when it is 1.
fn span(start: usize, len: usize) -> String {
    match len {
        0 => format!("{start},0"),
        1 => format!("{}", start + 1),
        _ => format!("{},{len}", start + 1),
    }
}

fn unified(seen: &Seen, old: Option<&str>, new: Option<&str>) -> (String, usize, usize) {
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
    // The old and new line counts before the current hunk, carried from one hunk to the next, so each line counts once.
    let (mut done, mut old_before, mut new_before) = (0, 0, 0);
    let mut k = 0;
    while k < changed.len() {
        let start = changed[k].saturating_sub(seen.context);
        let mut last = changed[k];
        // Two changes share a hunk when their context lines touch.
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

/// The files that changed, paired by path, as a file such as the Cursor list can be in one snapshot only. A change to
/// the final newline alone changes no line, so it does not count.
fn changes(before: &[Seen], after: &[Seen]) -> Vec<Value> {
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

/// Runs whystack mode through `run`, and keeps the diff of what it changed. The result gets "changed": the file count.
/// With the stamp of a preview, it gets "differs": true when the change is not the change of that preview, because
/// another program changed a file while the run ran.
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

/// The diff of a run that has not happened: `run` gives the stdout and stderr of `whystack mode --dry-run`, which
/// prints one JSON line {path, text} for each file that the run would change, and writes nothing. The result has
/// the same changes as `changes_json`, and "output": the messages of the dry run.
pub fn preview(
    project: &Path,
    run: impl FnOnce() -> Result<(String, String), String>,
) -> Result<String, String> {
    let (found, output) = preview_changes(project, run)?;
    let stamp = stamp(&found);
    Ok(json!({ "changes": found, "output": output, "stamp": stamp }).to_string())
}

/// What Apply says when it stops because the change is not the change of the preview.
pub const STALE: &str = "Apply stopped and changed nothing: the files changed after the preview, so Apply would make \
                         a different change. Press Full diff to see the new change.";

/// False when the diff that Apply will make is not the diff of the preview with this stamp: a file, the stack, or the
/// project config changed after the preview. `run` is the same dry run as for `preview`.
pub fn same_as_preview(
    project: &Path,
    seen: &str,
    run: impl FnOnce() -> Result<(String, String), String>,
) -> Result<bool, String> {
    let (found, _) = preview_changes(project, run)?;
    Ok(stamp(&found) == seen)
}

/// A short hash of a diff. Two previews with the same changes get the same stamp while the app runs.
fn stamp(found: &[Value]) -> String {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    Value::Array(found.to_vec()).to_string().hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

fn preview_changes(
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

/// The real path of a file that may not exist yet: the real path of the deepest folder that exists, then the rest.
/// whystack prints each path from `pwd -P`, so a link in the path of a project or of home still matches.
fn real(path: &Path) -> PathBuf {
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

/// The last diff of whystack mode in a project, or no changes when the app has made none since it started.
pub fn changes_json(dir: &str) -> Result<String, String> {
    let key = short(&crate::workspace::allowed(dir)?);
    let last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    Ok(last
        .iter()
        .find(|(k, _)| *k == key)
        .map_or_else(|| json!({ "changes": [] }), |(_, v)| v.clone())
        .to_string())
}

/// The files that whystack mode can write for a project, and which exist now, so the Apply page can mark each one new
/// or changed before anything runs.
pub fn files_json(dir: &str) -> Result<String, String> {
    let root = crate::workspace::allowed(dir)?;
    let mut files: Vec<Value> = PROJECT_FILES
        .iter()
        .map(|rel| json!({ "path": rel, "exists": root.join(rel).is_file(), "off": *rel == COPILOT }))
        .collect();
    let codex = home().map(|h| h.join(".codex/config.toml"));
    let text = codex
        .as_deref()
        .and_then(|f| fs::read_to_string(f).ok())
        .unwrap_or_default();
    // Codex trusts the project already when its table is in the file. Then whystack leaves the file as it is.
    if !text.contains(&format!("[projects.\"{}\"]", root.display())) {
        files.push(
            json!({ "path": "~/.codex/config.toml", "exists": codex.is_some_and(|f| f.is_file()) }),
        );
    }
    if let Some((file, name)) = cursor_file(&root) {
        files.push(json!({ "path": name, "exists": file.is_file(), "off": true }));
    }
    files.push(json!({ "path": "~/.claude.json", "exists": claude_file().is_some_and(|f| f.is_file()), "mcp": true }));
    // The servers that the project leaves off now, so the page shows each one as off.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_slug_matches_the_cursor_cli() {
        assert_eq!(cursor_slug("/Users/me/work/my_app"), "Users-me-work-my-app");
        assert_eq!(cursor_slug("/tmp/a--b/é x/"), "tmp-a-b-x");
    }

    fn seen(context: usize) -> Seen {
        Seen {
            old_name: "a/f".into(),
            new_name: "b/f".into(),
            path: "f".into(),
            text: None,
            context,
        }
    }

    #[test]
    fn a_new_file_is_all_added_lines() {
        let (diff, added, removed) = unified(&seen(3), None, Some("x\ny\n"));
        assert_eq!(diff, "--- /dev/null\n+++ b/f\n@@ -0,0 +1,2 @@\n+x\n+y\n");
        assert_eq!((added, removed), (2, 0));
    }

    #[test]
    fn a_change_keeps_context_and_git_line_numbers() {
        let old = "1\n2\n3\n4\n5\n6\n7\n8\n9\n";
        let new = "1\n2\n3\n4\nfive\n6\n7\n8\n9\n";
        let (diff, added, removed) = unified(&seen(3), Some(old), Some(new));
        assert_eq!(
            diff,
            "--- a/f\n+++ b/f\n@@ -2,7 +2,7 @@\n 2\n 3\n 4\n-5\n+five\n 6\n 7\n 8\n"
        );
        assert_eq!((added, removed), (1, 1));
    }

    #[test]
    fn far_changes_get_two_hunks_and_near_ones_one() {
        let lines = |swap: &[(usize, &str)]| -> String {
            (1..=20)
                .map(|n| {
                    swap.iter()
                        .find(|s| s.0 == n)
                        .map_or(format!("{n}\n"), |s| format!("{}\n", s.1))
                })
                .collect()
        };
        let old = lines(&[]);
        let far = lines(&[(2, "two"), (19, "nineteen")]);
        let (diff, ..) = unified(&seen(1), Some(&old), Some(&far));
        assert_eq!(diff.matches("@@ -").count(), 2);
        let near = lines(&[(5, "five"), (7, "seven")]);
        let (diff, ..) = unified(&seen(1), Some(&old), Some(&near));
        assert_eq!(diff.matches("@@ -").count(), 1);
    }

    #[test]
    fn a_home_file_shows_no_context() {
        let (diff, ..) = unified(&seen(0), Some("a\nb\n"), Some("a\nb\nc\n"));
        assert_eq!(diff, "--- a/f\n+++ b/f\n@@ -2,0 +3 @@\n+c\n");
    }

    #[test]
    fn mcp_env_and_headers_are_hidden() {
        let mut servers = json!({ "x": { "command": "run", "env": { "KEY": "secret" }, "headers": { "Auth": "t" } } });
        hide_secrets(&mut servers);
        assert_eq!(servers["x"]["env"]["KEY"], "(hidden)");
        assert_eq!(servers["x"]["headers"]["Auth"], "(hidden)");
        assert_eq!(servers["x"]["command"], "run");
    }

    /// A scratch project with a mode file, and no other file that whystack mode writes.
    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("whystack-preview-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join(".whystack")).unwrap();
        fs::write(dir.join(".whystack/config.toml"), "mode = \"design\"\n").unwrap();
        real(&dir)
    }

    fn line(path: &Path, text: Option<&str>) -> String {
        json!({ "path": path, "text": text }).to_string()
    }

    #[test]
    fn preview_diffs_the_dry_run_and_writes_nothing() {
        let dir = scratch("diff");
        let lines = [
            line(
                &dir.join(".whystack/config.toml"),
                Some("mode = \"engineering\"\n"),
            ),
            line(
                &dir.join(".claude/settings.local.json"),
                Some("{\n  \"a\": 1\n}\n"),
            ),
            // A path that is no file of whystack mode shows nowhere.
            line(&dir.join("other.txt"), Some("x\n")),
        ]
        .join("\n");
        let out = preview(&dir, || Ok((lines, "whystack: messages".into()))).unwrap();
        let value: Value = serde_json::from_str(&out).unwrap();
        let changes = value["changes"].as_array().unwrap();
        assert_eq!(changes.len(), 2);
        assert_eq!(changes[0]["path"], ".whystack/config.toml");
        assert_eq!(changes[0]["status"], "changed");
        assert_eq!(
            changes[0]["diff"],
            "--- a/.whystack/config.toml\n+++ b/.whystack/config.toml\n@@ -1 +1 @@\n-mode = \"design\"\n+mode = \"engineering\"\n"
        );
        assert_eq!(
            (changes[0]["added"].as_u64(), changes[0]["removed"].as_u64()),
            (Some(1), Some(1))
        );
        assert_eq!(changes[1]["path"], ".claude/settings.local.json");
        assert_eq!(changes[1]["status"], "new");
        assert_eq!(value["output"], "whystack: messages");
        // The preview read the files, and changed none.
        assert_eq!(
            fs::read_to_string(dir.join(".whystack/config.toml")).unwrap(),
            "mode = \"design\"\n"
        );
        assert!(!dir.join(".claude").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn apply_stops_when_the_files_changed_after_the_preview() {
        let dir = scratch("stamp");
        let file = dir.join(".whystack/config.toml");
        let lines = line(&file, Some("mode = \"engineering\"\n"));
        let out = preview(&dir, || Ok((lines.clone(), String::new()))).unwrap();
        let seen = serde_json::from_str::<Value>(&out).unwrap()["stamp"]
            .as_str()
            .unwrap()
            .to_string();
        assert_eq!(seen.len(), 16);
        // Nothing changed: Apply makes the change of the preview.
        assert_eq!(
            same_as_preview(&dir, &seen, || Ok((lines.clone(), String::new()))),
            Ok(true)
        );
        // Someone edits the project file after the preview: the same dry run now makes another diff.
        fs::write(&file, "mode = \"design\"\nmodel = \"opus\"\n").unwrap();
        assert_eq!(
            same_as_preview(&dir, &seen, || Ok((lines.clone(), String::new()))),
            Ok(false)
        );
        // The stack changed after the preview: the dry run prints other text.
        let other = line(&file, Some("mode = \"marketing\"\n"));
        fs::write(&file, "mode = \"design\"\n").unwrap();
        assert_eq!(
            same_as_preview(&dir, &seen, || Ok((other, String::new()))),
            Ok(false)
        );
        // A dry run that fails stops Apply too.
        assert!(same_as_preview(&dir, &seen, || Err("no mode named x".into())).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn preview_hides_each_secret_of_the_dry_run() {
        let dir = scratch("secret");
        let lines = [
            line(
                &dir.join(".codex/config.toml"),
                Some("[mcp_servers.x]\ncommand = \"run\"\nenv = { KEY = \"s3cret\" }\nhttp_headers.Auth = \"t0ken\"\n\n[mcp_servers.x.env_http_headers]\nA = \"B4\"\n"),
            ),
            line(
                &dir.join(".claude/settings.local.json"),
                Some("{\n  \"env\": {\n    \"KEY\": \"s3cret\"\n  },\n  \"headers\": {\"A\": \"t0ken\"}\n}\n"),
            ),
        ]
        .join("\n");
        let out = preview(&dir, || Ok((lines, String::new()))).unwrap();
        let value: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(value["changes"].as_array().unwrap().len(), 2);
        for secret in ["s3cret", "t0ken", "B4"] {
            assert!(!out.contains(secret), "the preview shows {secret}");
        }
        assert!(out.contains("(hidden)"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn apply_says_when_its_change_is_not_the_change_of_the_preview() {
        let dir = scratch("differs");
        let file = dir.join(".whystack/config.toml");
        let out = preview(&dir, || {
            Ok((line(&file, Some("mode = \"engineering\"\n")), String::new()))
        })
        .unwrap();
        let seen = serde_json::from_str::<Value>(&out).unwrap()["stamp"]
            .as_str()
            .unwrap()
            .to_string();
        let run = |text: &'static str| {
            let file = file.clone();
            move || {
                fs::write(&file, text).unwrap();
                Ok(json!({ "ok": true, "output": "" }).to_string())
            }
        };
        // The run writes what the preview showed.
        let same: Value = serde_json::from_str(
            &record(&dir, Some(&seen), run("mode = \"engineering\"\n")).unwrap(),
        )
        .unwrap();
        assert_eq!(same["differs"], Value::Null);
        // Another program changed the file while the run ran.
        fs::write(&file, "mode = \"design\"\n").unwrap();
        let other: Value = serde_json::from_str(
            &record(&dir, Some(&seen), run("mode = \"engineering\"\nx = 1\n")).unwrap(),
        )
        .unwrap();
        assert_eq!(other["differs"], true);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_secret_on_one_line_hides_the_line() {
        let json = "{\"mcpServers\":{\"p\":{\"command\":\"x\",\"env\":{\"K\":\"s3cret\"}}}}\n";
        assert_eq!(
            hide_json(json),
            "(hidden: an env or header value is on this line)\n"
        );
        let nested = "  \"p\": { \"headers\": { \"A\": \"t0ken\" } },\n";
        assert!(!hide_json(nested).contains("t0ken"));
        let toml = "[mcp_servers]\np = { command = \"x\", env = { K = \"s3cret\" } }\nmcp_servers.q.http_headers.A = \"t0ken\"\n";
        let hidden = hide_toml(toml);
        assert!(
            !hidden.contains("s3cret") && !hidden.contains("t0ken"),
            "{hidden}"
        );
        // A word that only holds a secret key, such as environment, stays.
        let plain = "{\n  \"environment\": \"prod\",\n  \"envoy\": 1\n}\n";
        assert_eq!(hide_json(plain), plain);
    }

    #[test]
    fn preview_shows_a_file_that_goes_away() {
        let dir = scratch("gone");
        let lines = line(&dir.join(".whystack/config.toml"), None);
        let value: Value =
            serde_json::from_str(&preview(&dir, || Ok((lines, String::new()))).unwrap()).unwrap();
        assert_eq!(value["changes"][0]["status"], "deleted");
        assert_eq!(value["changes"][0]["removed"], 1);
        assert!(dir.join(".whystack/config.toml").is_file());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn preview_with_no_change_and_a_failed_run() {
        let dir = scratch("none");
        let value: Value =
            serde_json::from_str(&preview(&dir, || Ok((String::new(), String::new()))).unwrap())
                .unwrap();
        assert_eq!(value["changes"], json!([]));
        assert_eq!(
            preview(&dir, || Err("needs --yes".into())),
            Err("needs --yes".to_string())
        );
        assert!(preview(&dir, || Ok(("not json".into(), String::new()))).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn real_path_of_a_file_that_is_not_there_yet() {
        let dir = scratch("real");
        assert_eq!(
            real(&dir.join("new/folder/file")),
            dir.join("new/folder/file")
        );
        #[cfg(unix)]
        {
            let link = dir.with_extension("link");
            let _ = fs::remove_file(&link);
            std::os::unix::fs::symlink(&dir, &link).unwrap();
            assert_eq!(
                real(&link.join(".codex/config.toml")),
                dir.join(".codex/config.toml")
            );
            let _ = fs::remove_file(&link);
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn codex_and_claude_secrets_are_hidden_line_by_line() {
        let toml = "[mcp_servers.x]\ncommand = \"run\"\nenv = { KEY = \"s\" }\nhttp_headers.Auth = \"t\"\n\n\
            [mcp_servers.x.env_http_headers]\nA = \"B\"\n[other]\nenv = \"keep\"\n";
        assert_eq!(
            hide_in_text(".codex/config.toml", toml),
            "[mcp_servers.x]\ncommand = \"run\"\nenv = { (hidden) }\nhttp_headers.Auth = \"(hidden)\"\n\n\
            [mcp_servers.x.env_http_headers]\nA = \"(hidden)\"\n[other]\nenv = \"keep\"\n"
        );
        let json = "{\n  \"env\": {\n    \"KEY\": \"s\",\n    \"B\": \"t\"\n  },\n  \"model\": \"x\",\n  \"headers\": {\"A\": \"b\"}\n}\n";
        assert_eq!(
            hide_in_text("settings.local.json", json),
            "{\n  \"env\": {\n    \"KEY\": \"(hidden)\",\n    \"B\": \"(hidden)\"\n  },\n  \"model\": \"x\",\n  \"headers\": { (hidden) }\n}\n"
        );
    }

    fn file(path: &str, text: Option<&str>) -> Seen {
        Seen {
            old_name: format!("a/{path}"),
            new_name: format!("b/{path}"),
            path: path.into(),
            text: text.map(str::to_string),
            context: 0,
        }
    }

    #[test]
    fn changes_pair_files_by_path_and_skip_a_newline_change() {
        let before = [file("a", Some("x\n")), file("c", Some("y"))];
        let after = [
            file("a", Some("x")),
            file("b", Some("new\n")),
            file("c", Some("z")),
        ];
        let found = changes(&before, &after);
        let paths: Vec<&str> = found
            .iter()
            .map(|c| c["path"].as_str().unwrap_or(""))
            .collect();
        assert_eq!(paths, ["c", "b"]);
        assert_eq!(found[1]["status"], "new");
    }

    #[test]
    fn long_file_with_one_change_stays_small_and_fast() {
        let old: Vec<String> = (0..50_000).map(|i| format!("line {i}")).collect();
        let mut new = old.clone();
        new[25_000] = "changed".into();
        let (old, new) = (old.join("\n"), new.join("\n"));
        let seen = Seen {
            old_name: "a".into(),
            new_name: "b".into(),
            path: "p".into(),
            text: None,
            context: CONTEXT,
        };
        let start = std::time::Instant::now();
        let (diff, added, removed) = unified(&seen, Some(&old), Some(&new));
        assert!(start.elapsed().as_millis() < 500);
        assert_eq!((added, removed), (1, 1));
        assert!(diff.contains("@@ -24998,7 +24998,7 @@"));
        assert_eq!(diff.lines().count(), 2 + 1 + 3 + 2 + 3);
    }
}
