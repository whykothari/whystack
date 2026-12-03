use crate::mac::state_dir;
use crate::providers::{PROVIDERS, save, seconds_now};
use crate::setup::{home, stack};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const DAYS: u64 = 30;
const COUNT_VERSION: u64 = 3;
const DAY_NANOS: u64 = 24 * 60 * 60 * 1_000_000_000;
const SKIP_FOLDERS: [&str; 2] = ["memory", "tool-results"];

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Claude,
    Codex,
    Copilot,
}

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

pub fn has_logs(id: &str) -> bool {
    SOURCES.iter().any(|s| s.id == id)
}

type Loads = HashMap<String, u64>;

#[derive(Clone, Default)]
struct DayCounts {
    skills: Loads,
    mcp: Loads,
}

impl DayCounts {
    fn add(&mut self, other: &DayCounts) {
        for (mine, theirs) in [
            (&mut self.skills, &other.skills),
            (&mut self.mcp, &other.mcp),
        ] {
            for (name, n) in theirs {
                *mine.entry(name.clone()).or_default() += n;
            }
        }
    }
}

#[derive(Clone, Default)]
struct Counts {
    days: BTreeMap<u64, DayCounts>,
}

impl Counts {
    fn add(&mut self, other: &Counts) {
        for (day, theirs) in &other.days {
            self.days.entry(*day).or_default().add(theirs);
        }
    }

    fn since(&self, day: u64) -> DayCounts {
        let mut out = DayCounts::default();
        for counts in self.days.range(day..).map(|(_, c)| c) {
            out.add(counts);
        }
        out
    }
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn record_day(line: &str) -> Option<u64> {
    let key = "\"timestamp\":\"";
    let at = line.find(key)? + key.len();
    let date = line.get(at..at + 10)?;
    let part = |r: std::ops::Range<usize>| date.get(r)?.parse::<i64>().ok();
    if date.as_bytes().get(4) != Some(&b'-') || date.as_bytes().get(7) != Some(&b'-') {
        return None;
    }
    let days = days_from_civil(part(0..4)?, part(5..7)?, part(8..10)?);
    u64::try_from(days).ok()
}

pub(crate) type LogFile = (PathBuf, usize, u64, u64);

#[derive(Clone)]
struct Entry {
    size: u64,
    time: u64,
    offset: u64,
    counts: Counts,
}

type Seen = HashMap<PathBuf, Entry>;

static SEEN: Mutex<Option<Seen>> = Mutex::new(None);

pub(crate) fn nanos(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_nanos()).unwrap_or(u64::MAX))
}

fn loads_json(loads: &Loads) -> Value {
    Value::Object(loads.iter().map(|(k, v)| (k.clone(), json!(v))).collect())
}

fn loads_of(value: &Value) -> Loads {
    value
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(k, v)| Some((k.clone(), v.as_u64()?)))
        .collect()
}

fn counts_file() -> Result<PathBuf, String> {
    Ok(state_dir()?.join("usage-counts.json"))
}

fn load_seen() -> Seen {
    let Some(saved) = counts_file()
        .ok()
        .and_then(|f| fs::read_to_string(f).ok())
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .filter(|v| v["version"] == COUNT_VERSION)
    else {
        return HashMap::new();
    };
    saved["files"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(path, e)| {
            let days = e["days"]
                .as_object()?
                .iter()
                .filter_map(|(day, c)| {
                    let counts = DayCounts {
                        skills: loads_of(&c["skills"]),
                        mcp: loads_of(&c["mcp"]),
                    };
                    Some((day.parse().ok()?, counts))
                })
                .collect();
            let entry = Entry {
                size: e["size"].as_u64()?,
                time: e["time"].as_u64()?,
                offset: e["offset"].as_u64()?,
                counts: Counts { days },
            };
            Some((PathBuf::from(path), entry))
        })
        .collect()
}

fn store_seen(seen: &Seen) -> Result<(), String> {
    let files: Map<String, Value> = seen
        .iter()
        .map(|(path, e)| {
            let days: Map<String, Value> = e
                .counts
                .days
                .iter()
                .map(|(day, c)| {
                    let value =
                        json!({ "skills": loads_json(&c.skills), "mcp": loads_json(&c.mcp) });
                    (day.to_string(), value)
                })
                .collect();
            let value = json!({ "size": e.size, "time": e.time, "offset": e.offset, "days": days });
            (path.to_string_lossy().into_owned(), value)
        })
        .collect();
    save(
        &counts_file()?,
        &json!({ "version": COUNT_VERSION, "files": files }).to_string(),
    )
}

pub(crate) fn logs(dir: &Path, since: SystemTime, source: usize, out: &mut Vec<LogFile>) {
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
            if !SKIP_FOLDERS.contains(&entry.file_name().to_string_lossy().as_ref()) {
                logs(&path, since, source, out);
            }
        } else if meta.is_file()
            && (path.extension().is_some_and(|x| x == "jsonl")
                || is_zst(&path) && !path.with_extension("").exists())
            && modified >= since
        {
            out.push((path, source, meta.len(), nanos(modified)));
        }
    }
}

fn names_between<'a>(text: &'a str, start: &str, end: char) -> impl Iterator<Item = &'a str> {
    text.match_indices(start).filter_map(move |(at, _)| {
        let rest = &text[at + start.len()..];
        let name = &rest[..rest.find(end)?];
        Some(name.rsplit(':').next().unwrap_or(name))
    })
}

fn codex_names(text: &str) -> impl Iterator<Item = &str> {
    text.match_indices("/SKILL.md").filter_map(|(at, _)| {
        let before = &text[..at];
        let start = before.rfind("skills/")? + "skills/".len();
        let name = &before[start..];
        (!name.is_empty() && !name.contains('/')).then_some(name)
    })
}

fn codex_reads(line: &str) -> Vec<String> {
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
    let command = command.join(" ");
    let mut names: Vec<String> = codex_names(&command).map(str::to_string).collect();
    names.sort();
    names.dedup();
    names
}

fn value_after<'a>(text: &'a str, start: &str, key: &str) -> impl Iterator<Item = &'a str> {
    let key = format!("\"{key}\":\"");
    text.match_indices(start).filter_map(move |(at, _)| {
        let rest = &text[at + start.len()..];
        let from = rest.find(&key)? + key.len();
        let value = &rest[from..];
        Some(&value[..value.find('"')?])
    })
}

fn mcp_server(tool: &str) -> Option<&str> {
    let rest = tool.strip_prefix("mcp__")?;
    rest.find("__").map(|end| &rest[..end])
}

pub(crate) fn read_lines(path: &Path, from: u64) -> Option<(u64, String)> {
    if is_zst(path) {
        let text = decode_zst(path)?;
        return Some((
            fs::metadata(path).ok()?.len(),
            String::from_utf8_lossy(&text).into_owned(),
        ));
    }
    let mut file = File::open(path).ok()?;
    file.seek(SeekFrom::Start(from)).ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    let full = bytes
        .iter()
        .rposition(|b| *b == b'\n')
        .map_or(0, |at| at + 1);
    bytes.truncate(full);
    Some((
        from + full as u64,
        String::from_utf8_lossy(&bytes).into_owned(),
    ))
}

pub(crate) fn is_zst(path: &Path) -> bool {
    path.to_string_lossy().ends_with(".jsonl.zst")
}

const MAX_DECODED: u64 = 512 * 1024 * 1024;

fn decode_zst(path: &Path) -> Option<Vec<u8>> {
    let mut input = BufReader::new(File::open(path).ok()?);
    let mut out = Vec::new();
    while !input.fill_buf().ok()?.is_empty() {
        let frame = ruzstd::decoding::StreamingDecoder::new(&mut input).ok()?;
        frame
            .take(MAX_DECODED + 1 - out.len() as u64)
            .read_to_end(&mut out)
            .ok()?;
        if out.len() as u64 > MAX_DECODED {
            return None;
        }
    }
    Some(out)
}

fn count_text(text: &str, kind: Kind, fallback: u64) -> Counts {
    let mut out = Counts::default();
    for line in text.lines() {
        let day = record_day(line).unwrap_or(fallback);
        let counts = count_record(line, kind);
        if !counts.skills.is_empty() || !counts.mcp.is_empty() {
            out.days.entry(day).or_default().add(&counts);
        }
    }
    out
}

fn count_record(text: &str, kind: Kind) -> DayCounts {
    let mut counts = DayCounts::default();
    let add = |loads: &mut Loads, name: &str| *loads.entry(name.to_string()).or_default() += 1;
    match kind {
        Kind::Claude => {
            for name in names_between(text, "\"skill\":\"", '"').chain(names_between(
                text,
                "<command-name>/",
                '<',
            )) {
                add(&mut counts.skills, name);
            }
            for server in value_after(text, "\"type\":\"tool_use\",", "name").filter_map(mcp_server)
            {
                add(&mut counts.mcp, server);
            }
        }
        Kind::Codex => {
            for name in text.lines().flat_map(codex_reads) {
                add(&mut counts.skills, &name);
            }
        }
        Kind::Copilot => {
            for name in codex_names(text) {
                add(&mut counts.skills, name);
            }
        }
    }
    if kind == Kind::Codex {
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

fn plan(seen: &Seen, (path, _, size, time): &LogFile) -> Option<(u64, Counts)> {
    match seen.get(path) {
        Some(e) if e.size == *size && e.time == *time => None,
        Some(e) if *size >= e.size && *time >= e.time && e.offset <= *size && !is_zst(path) => {
            Some((e.offset, e.counts.clone()))
        }
        _ => Some((0, Counts::default())),
    }
}

fn count_all(files: &[LogFile], first_day: u64) -> Vec<Counts> {
    let mut lock = SEEN.lock().unwrap_or_else(|p| p.into_inner());
    let seen = lock.get_or_insert_with(load_seen);
    let todo: Vec<(usize, u64, Counts)> = files
        .iter()
        .enumerate()
        .filter_map(|(i, file)| plan(seen, file).map(|(from, before)| (i, from, before)))
        .collect();
    let workers = thread::available_parallelism().map_or(4, |n| n.get());
    let chunk = todo.len().div_ceil(workers).max(1);
    let counted: Vec<(usize, Entry)> = thread::scope(|scope| {
        let handles: Vec<_> = todo
            .chunks(chunk)
            .map(|part| {
                scope.spawn(move || {
                    part.iter()
                        .filter_map(|(i, from, before)| {
                            let (path, source, size, time) = &files[*i];
                            let (offset, text) = read_lines(path, *from)?;
                            let mut counts = before.clone();
                            counts.add(&count_text(
                                &text,
                                SOURCES[*source].kind,
                                *time / DAY_NANOS,
                            ));
                            Some((
                                *i,
                                Entry {
                                    size: *size,
                                    time: *time,
                                    offset,
                                    counts,
                                },
                            ))
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap_or_default())
            .collect()
    });
    let changed = !counted.is_empty() || seen.len() != files.len();
    for (i, mut entry) in counted {
        entry.counts.days.retain(|day, _| *day >= first_day);
        seen.insert(files[i].0.clone(), entry);
    }
    seen.retain(|path, _| files.iter().any(|f| &f.0 == path));
    if changed {
        let _ = store_seen(seen);
    }
    files
        .iter()
        .map(|f| seen.get(&f.0).map(|e| e.counts.clone()).unwrap_or_default())
        .collect()
}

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

fn dir_names(dirs: Vec<PathBuf>) -> Vec<String> {
    let mut names: Vec<String> = dirs
        .iter()
        .filter_map(|d| d.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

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

fn result_file() -> Result<PathBuf, String> {
    Ok(state_dir()?.join("usage.json"))
}

pub fn usage_json(fresh: bool) -> Result<String, String> {
    let file = result_file()?;
    if !fresh
        && let Some(mut saved) = fs::read_to_string(&file)
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
    {
        saved["cached"] = json!(true);
        return Ok(saved.to_string());
    }
    let mut result = count_usage()?;
    result["readAt"] = json!(seconds_now());
    if let Err(e) = save(&file, &result.to_string()) {
        result["saveError"] = json!(e);
    }
    result["cached"] = json!(false);
    Ok(result.to_string())
}

fn count_usage() -> Result<Value, String> {
    let root = stack()?;
    let home = home().ok_or("cannot find your home folder")?;
    if !root.join("roles").is_dir() {
        return Err("cannot read roles".to_string());
    }

    let since = SystemTime::now() - Duration::from_secs(DAYS * 24 * 60 * 60);
    let mut files = Vec::new();
    for (i, source) in SOURCES.iter().enumerate() {
        if !crate::connected::usable(source.id) {
            continue;
        }
        logs(&home.join(source.dir), since, i, &mut files);
    }
    let mut skill_loads: HashMap<String, ByProvider> = HashMap::new();
    let mut mcp_calls: HashMap<String, ByProvider> = HashMap::new();
    let first_day = nanos(since) / DAY_NANOS;
    for (counts, file) in count_all(&files, first_day).iter().zip(&files) {
        let id = SOURCES[file.1].id;
        let counts = counts.since(first_day);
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

    let roles = owners(&root.join("roles"));
    let tools = owners(&root.join("tools"));
    let mut skills = Vec::new();
    let mut stack_loads: ByProvider = BTreeMap::new();
    for (kind, list) in [("role", &roles), ("tool", &tools)] {
        for (owner, dir) in list {
            let names = if kind == "role" {
                dir_names(crate::shelf::skill_dirs(&root, owner))
            } else {
                skill_names(dir)
            };
            for name in names {
                let by = skill_loads.get(&name).cloned().unwrap_or_default();
                for (id, n) in &by {
                    *stack_loads.entry(id).or_default() += n;
                }
                skills.push(json!({ "name": name, "owner": owner, "kind": kind, "by": by_json(&by), "total": sum(&by) }));
            }
        }
    }
    sort_rows(&mut skills, "name");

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
            let read = has_logs(p.id) && crate::connected::usable(p.id);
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
    }))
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
    fn counts_a_codex_read_once() {
        let read = r#"{"type":"event_msg","payload":{"type":"item_completed","item":{"type":"CommandExecution","command":["/bin/zsh","-lc","cat ~/.agents/skills/unslop/SKILL.md ~/.agents/skills/bro/SKILL.md ~/.agents/skills/unslop/SKILL.md"],"aggregated_output":"see skills/grilling/SKILL.md"}}}"#;
        let call = r#"{"type":"response_item","payload":{"type":"custom_tool_call","name":"exec","input":"cat ~/.agents/skills/unslop/SKILL.md"}}"#;
        let said = r#"{"type":"response_item","payload":{"type":"message","role":"assistant","content":"I read skills/unslop/SKILL.md"}}"#;
        let text = [
            read,
            call,
            said,
            "{\"type\":\"world_state\",\"skills/unslop/SKILL.md\"}",
        ]
        .join("\n");
        let counts = count_record(&text, Kind::Codex);
        assert_eq!(counts.skills.get("unslop"), Some(&1));
        assert_eq!(counts.skills.get("bro"), Some(&1));
        assert_eq!(counts.skills.get("grilling"), None);
    }

    #[test]
    fn reads_only_new_full_lines() {
        let dir = std::env::temp_dir().join(format!("whystack-usage-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("log.jsonl");
        fs::write(&path, "{\"skill\":\"a\"}\n{\"skill\":\"b").unwrap();
        let (offset, text) = read_lines(&path, 0).unwrap();
        assert_eq!(
            count_text(&text, Kind::Claude, 5).since(0).skills.get("a"),
            Some(&1)
        );
        assert!(!text.contains("\"b"));
        fs::write(&path, "{\"skill\":\"a\"}\n{\"skill\":\"b\"}\n").unwrap();
        let (_, rest) = read_lines(&path, offset).unwrap();
        assert_eq!(rest, "{\"skill\":\"b\"}\n");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn reads_compressed_logs() {
        let dir = std::env::temp_dir().join(format!("whystack-zst-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let frames: [u8; 54] = [
            40, 181, 47, 253, 4, 88, 113, 0, 0, 123, 34, 115, 107, 105, 108, 108, 34, 58, 34, 97,
            34, 125, 10, 41, 74, 39, 184, 40, 181, 47, 253, 4, 88, 113, 0, 0, 123, 34, 115, 107,
            105, 108, 108, 34, 58, 34, 98, 34, 125, 10, 87, 38, 161, 152,
        ];
        let path = dir.join("log.jsonl.zst");
        fs::write(&path, frames).unwrap();
        let (offset, text) = read_lines(&path, 0).unwrap();
        assert_eq!(offset, 54);
        assert_eq!(text, "{\"skill\":\"a\"}\n{\"skill\":\"b\"}\n");
        let mut files = Vec::new();
        logs(&dir, UNIX_EPOCH, 0, &mut files);
        assert_eq!(files.len(), 1);
        fs::write(dir.join("log.jsonl"), "").unwrap();
        files.clear();
        logs(&dir, UNIX_EPOCH, 0, &mut files);
        assert_eq!(files.len(), 1);
        assert!(files[0].0.ends_with("log.jsonl"));
        fs::write(&path, "not zstd").unwrap();
        assert!(read_lines(&path, 0).is_none());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn counts_each_record_on_its_day() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2000, 3, 1), 11_017);
        let day = |y, m, d| u64::try_from(days_from_civil(y, m, d)).unwrap();
        let text = "{\"skill\":\"old\",\"timestamp\":\"2026-09-01T10:00:00Z\"}\n\
                    {\"skill\":\"new\",\"timestamp\":\"2026-11-20T10:00:00Z\"}\n\
                    {\"skill\":\"none\"}\n";
        let counts = count_text(text, Kind::Claude, day(2026, 11, 21));
        let recent = counts.since(day(2026, 10, 22));
        assert_eq!(recent.skills.get("new"), Some(&1));
        assert_eq!(recent.skills.get("none"), Some(&1));
        assert_eq!(recent.skills.get("old"), None);
        assert_eq!(counts.since(0).skills.get("old"), Some(&1));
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
