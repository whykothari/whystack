use super::*;

pub const DAYS: u64 = 30;
pub const COUNT_VERSION: u64 = 4;
pub const DAY_NANOS: u64 = 24 * 60 * 60 * 1_000_000_000;
pub const SKIP_FOLDERS: [&str; 2] = ["memory", "tool-results"];

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Claude,
    Codex,
    Copilot,
}

pub struct Source {
    pub id: &'static str,
    pub dir: &'static str,
    pub kind: Kind,
}

pub const SOURCES: [Source; 3] = [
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

pub type Loads = HashMap<String, u64>;

#[derive(Clone, Default)]
pub struct DayCounts {
    pub skills: Loads,
    pub mcp: Loads,
}

impl DayCounts {
    pub fn add(&mut self, other: &DayCounts) {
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
pub struct Counts {
    pub days: BTreeMap<u64, DayCounts>,
}

impl Counts {
    pub fn add(&mut self, other: &Counts) {
        for (day, theirs) in &other.days {
            self.days.entry(*day).or_default().add(theirs);
        }
    }

    pub fn since(&self, day: u64) -> DayCounts {
        let mut out = DayCounts::default();
        for counts in self.days.range(day..).map(|(_, c)| c) {
            out.add(counts);
        }
        out
    }
}

pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn record_day(line: &str) -> Option<u64> {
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

pub type LogFile = (PathBuf, usize, u64, u64);

#[derive(Clone)]
pub struct Entry {
    pub size: u64,
    pub time: u64,
    pub offset: u64,
    pub counts: Counts,
}

pub type Seen = HashMap<PathBuf, Entry>;

pub static SEEN: Mutex<Option<Seen>> = Mutex::new(None);

pub fn nanos(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_nanos()).unwrap_or(u64::MAX))
}

pub fn loads_json(loads: &Loads) -> Value {
    Value::Object(loads.iter().map(|(k, v)| (k.clone(), json!(v))).collect())
}

pub fn loads_of(value: &Value) -> Loads {
    value
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(k, v)| Some((k.clone(), v.as_u64()?)))
        .collect()
}

pub fn counts_file() -> Result<PathBuf, String> {
    Ok(state_dir()?.join("usage-counts.json"))
}

pub fn load_seen() -> Seen {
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

pub fn store_seen(seen: &Seen) -> Result<(), String> {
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

pub fn logs(dir: &Path, since: SystemTime, source: usize, out: &mut Vec<LogFile>) {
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

pub fn names_between<'a>(text: &'a str, start: &str, end: char) -> impl Iterator<Item = &'a str> {
    text.match_indices(start).filter_map(move |(at, _)| {
        let rest = &text[at + start.len()..];
        Some(&rest[..rest.find(end)?])
    })
}

pub fn skill_paths(text: &str) -> impl Iterator<Item = &str> {
    text.match_indices("/SKILL.md").filter_map(|(at, _)| {
        let before = &text[..at];
        let from = before.rfind(|c: char| c.is_whitespace() || "\"'`=(".contains(c)).map_or(0, |i| i + 1);
        let skills = before.rfind("skills/")?;
        let name = &before[skills + "skills/".len()..];
        (skills >= from && !name.is_empty() && !name.contains('/')).then_some(&before[from..])
    })
}

pub fn skill_key(path: &str, home: Option<&Path>) -> String {
    let full = match (path.strip_prefix("~/"), home) {
        (Some(rest), Some(home)) => home.join(rest),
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
    let command = command.join(" ");
    let home = home();
    let mut names: Vec<String> = skill_paths(&command).map(|p| skill_key(p, home.as_deref())).collect();
    names.sort();
    names.dedup();
    names
}

pub fn value_after<'a>(text: &'a str, start: &str, key: &str) -> impl Iterator<Item = &'a str> {
    let key = format!("\"{key}\":\"");
    text.match_indices(start).filter_map(move |(at, _)| {
        let rest = &text[at + start.len()..];
        let from = rest.find(&key)? + key.len();
        let value = &rest[from..];
        Some(&value[..value.find('"')?])
    })
}

pub fn mcp_server(tool: &str) -> Option<&str> {
    let rest = tool.strip_prefix("mcp__")?;
    rest.find("__").map(|end| &rest[..end])
}

pub fn read_lines(path: &Path, from: u64) -> Option<(u64, String)> {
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

pub fn is_zst(path: &Path) -> bool {
    path.to_string_lossy().ends_with(".jsonl.zst")
}

pub const MAX_DECODED: u64 = 512 * 1024 * 1024;

pub fn decode_zst(path: &Path) -> Option<Vec<u8>> {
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

pub fn count_text(text: &str, kind: Kind, fallback: u64) -> Counts {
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

pub fn count_record(text: &str, kind: Kind) -> DayCounts {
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
            let home = home();
            for path in skill_paths(text) {
                add(&mut counts.skills, &skill_key(path, home.as_deref()));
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

pub fn plan(seen: &Seen, (path, _, size, time): &LogFile) -> Option<(u64, Counts)> {
    match seen.get(path) {
        Some(e) if e.size == *size && e.time == *time => None,
        Some(e) if *size >= e.size && *time >= e.time && e.offset <= *size && !is_zst(path) => {
            Some((e.offset, e.counts.clone()))
        }
        _ => Some((0, Counts::default())),
    }
}
