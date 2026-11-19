//! How often agents loaded each skill and called each MCP server in the last 30 days, per provider.
//! It reads the session logs of each provider that keeps them on this computer, and nothing leaves it.

use crate::providers::PROVIDERS;
use crate::setup::{home, stack};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, SystemTime};

const DAYS: u64 = 30;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Claude,
    Codex,
    Copilot,
}

/// A provider whose session logs the page can read: its id in `PROVIDERS`, and its log folder in your home folder.
struct Source {
    id: &'static str,
    dir: &'static str,
    kind: Kind,
}

const SOURCES: [Source; 3] = [
    Source {
        id: "claude",
        dir: ".claude/projects",
        kind: Kind::Claude,
    },
    Source {
        id: "codex",
        dir: ".codex/sessions",
        kind: Kind::Codex,
    },
    Source {
        id: "copilot",
        dir: ".copilot/session-state",
        kind: Kind::Copilot,
    },
];

/// True when the page can read the session logs of this provider.
pub fn has_logs(id: &str) -> bool {
    SOURCES.iter().any(|s| s.id == id)
}

/// A count per name.
type Loads = HashMap<String, u64>;

/// What one log file holds: the skills that it loads, and the MCP servers that it calls.
#[derive(Clone, Default)]
struct Counts {
    skills: Loads,
    mcp: Loads,
}

/// A log file: its path, its source in `SOURCES`, its size, and its time.
type LogFile = (PathBuf, usize, u64, SystemTime);

/// Each log file read so far: its size, its time, and its counts.
type Seen = HashMap<PathBuf, (u64, SystemTime, Counts)>;

/// The logs can hold many gigabytes. A file that has the same size and time as before keeps its old count.
static SEEN: Mutex<Option<Seen>> = Mutex::new(None);

/// Every .jsonl file under a folder that changed in the time window.
fn logs(dir: &Path, since: SystemTime, source: usize, out: &mut Vec<LogFile>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        if meta.is_dir() {
            logs(&path, since, source, out);
        } else if meta.is_file()
            && path.extension().is_some_and(|x| x == "jsonl")
            && modified >= since
        {
            out.push((path, source, meta.len(), modified));
        }
    }
}

/// Each name that follows `start` and ends before `end`, such as the skill in "skill":"<name>".
fn names_between<'a>(text: &'a str, start: &str, end: char) -> impl Iterator<Item = &'a str> {
    text.match_indices(start).filter_map(move |(at, _)| {
        let rest = &text[at + start.len()..];
        let name = &rest[..rest.find(end)?];
        // A plugin skill is "plugin:name". The skill name is the last part.
        Some(name.rsplit(':').next().unwrap_or(name))
    })
}

/// Codex reads a skill as a file, so its logs name ".../skills/<name>/SKILL.md".
fn codex_names(text: &str) -> impl Iterator<Item = &str> {
    text.match_indices("/SKILL.md").filter_map(|(at, _)| {
        let before = &text[..at];
        let start = before.rfind("skills/")? + "skills/".len();
        let name = &before[start..];
        (!name.is_empty() && !name.contains('/')).then_some(name)
    })
}

/// The value of each `"key":"<value>"` that follows `start` in the same record.
fn value_after<'a>(text: &'a str, start: &str, key: &str) -> impl Iterator<Item = &'a str> {
    let key = format!("\"{key}\":\"");
    text.match_indices(start).filter_map(move |(at, _)| {
        let rest = &text[at + start.len()..];
        let from = rest.find(&key)? + key.len();
        let value = &rest[from..];
        Some(&value[..value.find('"')?])
    })
}

/// The server of an MCP tool name such as "mcp__pencil__execute".
fn mcp_server(tool: &str) -> Option<&str> {
    let rest = tool.strip_prefix("mcp__")?;
    rest.find("__").map(|end| &rest[..end])
}

fn count_file(path: &Path, kind: Kind) -> Counts {
    let mut counts = Counts::default();
    let Ok(bytes) = fs::read(path) else {
        return counts;
    };
    let text = String::from_utf8_lossy(&bytes);
    let add = |loads: &mut Loads, name: &str| *loads.entry(name.to_string()).or_default() += 1;
    match kind {
        Kind::Claude => {
            for name in names_between(&text, "\"skill\":\"", '"').chain(names_between(
                &text,
                "<command-name>/",
                '<',
            )) {
                add(&mut counts.skills, name);
            }
            // Only a tool_use record is a call. The tool lists in a log also name each MCP tool.
            for server in
                value_after(&text, "\"type\":\"tool_use\",", "name").filter_map(mcp_server)
            {
                add(&mut counts.mcp, server);
            }
        }
        Kind::Codex | Kind::Copilot => {
            for name in codex_names(&text) {
                add(&mut counts.skills, name);
            }
        }
    }
    if kind == Kind::Codex {
        // Codex logs each MCP call once as a completed McpToolCall item.
        for line in text
            .lines()
            .filter(|l| l.contains("\"type\":\"item_completed\""))
        {
            for server in value_after(line, "\"type\":\"McpToolCall\",", "server") {
                add(&mut counts.mcp, server);
            }
        }
    }
    counts
}

/// The counts of each file, read on all cores. Files with a count from before are not read again.
fn count_all(files: &[LogFile]) -> Vec<Counts> {
    let mut seen = SEEN.lock().unwrap_or_else(|p| p.into_inner());
    let seen = seen.get_or_insert_with(HashMap::new);
    let mut out: Vec<Option<Counts>> = files
        .iter()
        .map(|(path, _, size, time)| match seen.get(path) {
            Some((s, t, counts)) if s == size && t == time => Some(counts.clone()),
            _ => None,
        })
        .collect();
    let todo: Vec<usize> = (0..files.len()).filter(|i| out[*i].is_none()).collect();
    let workers = thread::available_parallelism().map_or(4, |n| n.get());
    let chunk = todo.len().div_ceil(workers).max(1);
    let counted: Vec<(usize, Counts)> = thread::scope(|scope| {
        let handles: Vec<_> = todo
            .chunks(chunk)
            .map(|part| {
                scope.spawn(move || {
                    part.iter()
                        .map(|&i| (i, count_file(&files[i].0, SOURCES[files[i].1].kind)))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap_or_default())
            .collect()
    });
    for (i, counts) in counted {
        let (path, _, size, time) = &files[i];
        seen.insert(path.clone(), (*size, *time, counts.clone()));
        out[i] = Some(counts);
    }
    out.into_iter().map(Option::unwrap_or_default).collect()
}

/// A count per provider id, with only the providers that the page reads.
type ByProvider = BTreeMap<&'static str, u64>;

fn by_json(by: &ByProvider) -> Value {
    let map: Map<String, Value> = by
        .iter()
        .map(|(id, n)| (id.to_string(), json!(n)))
        .collect();
    Value::Object(map)
}

fn sum(by: &ByProvider) -> u64 {
    by.values().sum()
}

/// Each skill folder name under `<owner>/skills/`.
fn skill_names(owner: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(owner.join("skills"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|f| f.path().join("SKILL.md").is_file())
        .map(|f| f.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// The folders under roles/ or tools/. A tool folder is optional, because branches from before tools/ have none.
fn owners(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut list: Vec<(String, PathBuf)> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
        .collect();
    list.sort();
    list
}

/// The MCP server names in the mcp.json of a tool.
fn tool_servers(tool: &Path) -> Vec<String> {
    let text = fs::read_to_string(tool.join("mcp.json")).unwrap_or_default();
    let parsed: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    let mut names: Vec<String> = parsed["mcpServers"]
        .as_object()
        .map(|servers| servers.keys().cloned().collect())
        .unwrap_or_default();
    names.sort();
    names
}

fn sort_rows(rows: &mut [Value], key: &str) {
    rows.sort_by(|a, b| {
        b["total"]
            .as_u64()
            .cmp(&a["total"].as_u64())
            .then(a[key].as_str().cmp(&b[key].as_str()))
    });
}

pub fn usage_json() -> Result<String, String> {
    let root = stack()?;
    let home = home().ok_or("cannot find your home folder")?;
    if !root.join("roles").is_dir() {
        return Err("cannot read roles".to_string());
    }

    let since = SystemTime::now() - Duration::from_secs(DAYS * 24 * 60 * 60);
    let mut files = Vec::new();
    for (i, source) in SOURCES.iter().enumerate() {
        logs(&home.join(source.dir), since, i, &mut files);
    }
    let mut skill_loads: HashMap<String, ByProvider> = HashMap::new();
    let mut mcp_calls: HashMap<String, ByProvider> = HashMap::new();
    for (counts, file) in count_all(&files).iter().zip(&files) {
        let id = SOURCES[file.1].id;
        for (name, n) in &counts.skills {
            *skill_loads
                .entry(name.clone())
                .or_default()
                .entry(id)
                .or_default() += n;
        }
        for (server, n) in &counts.mcp {
            *mcp_calls
                .entry(server.clone())
                .or_default()
                .entry(id)
                .or_default() += n;
        }
    }

    // Skills of the roles and the tools.
    let roles = owners(&root.join("roles"));
    let tools = owners(&root.join("tools"));
    let mut skills = Vec::new();
    let mut stack_loads: ByProvider = BTreeMap::new();
    for (kind, list) in [("role", &roles), ("tool", &tools)] {
        for (owner, dir) in list {
            for name in skill_names(dir) {
                let by = skill_loads.get(&name).cloned().unwrap_or_default();
                for (id, n) in &by {
                    *stack_loads.entry(id).or_default() += n;
                }
                skills.push(json!({ "name": name, "owner": owner, "kind": kind, "by": by_json(&by), "total": sum(&by) }));
            }
        }
    }
    sort_rows(&mut skills, "name");

    // A tool counts the loads of its skills and the calls to its MCP servers.
    let mut server_tool: HashMap<String, String> = HashMap::new();
    let mut tool_rows = Vec::new();
    for (name, dir) in &tools {
        let names = skill_names(dir);
        let servers = tool_servers(dir);
        let mut by: ByProvider = BTreeMap::new();
        for counts in names
            .iter()
            .filter_map(|n| skill_loads.get(n))
            .chain(servers.iter().filter_map(|s| mcp_calls.get(s)))
        {
            for (id, n) in counts {
                *by.entry(id).or_default() += n;
            }
        }
        for server in &servers {
            server_tool.insert(server.clone(), name.clone());
        }
        tool_rows.push(json!({ "name": name, "skills": names, "servers": servers, "by": by_json(&by), "total": sum(&by) }));
    }
    sort_rows(&mut tool_rows, "name");

    let mut servers: Vec<Value> = mcp_calls
        .iter()
        .map(|(server, by)| json!({ "server": server, "tool": server_tool.get(server), "by": by_json(by), "total": sum(by) }))
        .collect();
    sort_rows(&mut servers, "server");

    let providers: Vec<Value> = PROVIDERS
        .iter()
        .map(|p| {
            let read = has_logs(p.id);
            let sessions = SOURCES
                .iter()
                .position(|s| s.id == p.id)
                .map(|i| files.iter().filter(|f| f.1 == i).count());
            let calls: u64 = mcp_calls.values().filter_map(|by| by.get(p.id)).sum();
            json!({
                "id": p.id,
                "name": p.name,
                "logs": read,
                "sessions": sessions,
                "skill_loads": stack_loads.get(p.id).copied().unwrap_or(0),
                "mcp_calls": calls,
            })
        })
        .collect();

    Ok(json!({
        "days": DAYS,
        "providers": providers,
        "skills": skills,
        "tools": tool_rows,
        "mcp": servers,
    })
    .to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_skill_names() {
        let claude = r#"{"input":{"skill":"grilling"}} <command-name>/unslop</command-name> {"skill":"codex:rescue"}"#;
        let found: Vec<&str> = names_between(claude, "\"skill\":\"", '"')
            .chain(names_between(claude, "<command-name>/", '<'))
            .collect();
        assert_eq!(found, ["grilling", "rescue", "unslop"]);
        let codex = "cat /x/.agents/skills/bro/SKILL.md and skills/a/b/SKILL.md";
        assert_eq!(codex_names(codex).collect::<Vec<_>>(), ["bro"]);
    }

    #[test]
    fn finds_mcp_calls() {
        let claude = r#"{"name":"mcp__pencil__get_style","defer_loading":true} {"type":"tool_use","id":"toolu_1","name":"mcp__pencil__execute","input":{}} {"type":"tool_use","id":"toolu_2","name":"Bash"}"#;
        let found: Vec<&str> = value_after(claude, "\"type\":\"tool_use\",", "name")
            .filter_map(mcp_server)
            .collect();
        assert_eq!(found, ["pencil"]);
        let codex = r#"{"payload":{"type":"item_completed","item":{"type":"McpToolCall","id":"x","server":"codex_apps","tool":"drive.list"}}}"#;
        assert_eq!(
            value_after(codex, "\"type\":\"McpToolCall\",", "server").collect::<Vec<_>>(),
            ["codex_apps"]
        );
    }
}
