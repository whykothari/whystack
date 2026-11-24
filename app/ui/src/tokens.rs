//! The tokens that Claude Code and Codex used in the last 30 days, per hour, provider, and model, with
//! a cost estimate at API prices. It reads the session logs on this computer the way T3 Code does.
//! Only the counts leave this module. The page groups the hours into local days itself.

use crate::mac::state_dir;
use crate::prices::{self, Table};
use crate::providers::{save, seconds_now};
use crate::setup::home;
use crate::usage::{LogFile, logs, nanos, read_lines};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, SystemTime};

const DAYS: u64 = 30;
/// Raise it when the reading rules change, so the saved records are read again.
const READ_VERSION: u64 = 1;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Claude,
    Codex,
}

const SOURCES: [(&str, &str, Kind); 3] = [
    ("claude", ".claude/projects", Kind::Claude),
    ("codex", ".codex/sessions", Kind::Codex),
    ("codex", ".codex/archived_sessions", Kind::Codex),
];

/// The token kinds of one request, in this order. Output holds the reasoning tokens too.
const UNCACHED: usize = 0;
const CACHED: usize = 1;
const WRITE: usize = 2;
const WRITE_1H: usize = 3;
const OUTPUT: usize = 4;
const REASONING: usize = 5;

/// One model request.
#[derive(Clone, Debug, PartialEq)]
struct Rec {
    /// Claude repeats a message for each content block and in resumed sessions, so it counts once per key.
    key: Option<String>,
    hour: u64,
    model: String,
    fast: bool,
    tokens: [u64; 6],
}

fn count(v: &Value) -> u64 {
    v.as_f64()
        .filter(|n| n.is_finite() && *n > 0.0)
        .map_or(0, |n| n as u64)
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Milliseconds since 1970 of an ISO 8601 time such as 2026-11-20T05:52:46.209Z or ...+05:30.
fn parse_time(text: &str) -> Option<i64> {
    let b = text.as_bytes();
    if b.len() < 19 || b[4] != b'-' || b[7] != b'-' || b[13] != b':' || b[16] != b':' {
        return None;
    }
    let n = |r: std::ops::Range<usize>| text.get(r)?.parse::<i64>().ok();
    let (y, mo, d, h, mi, s) = (
        n(0..4)?,
        n(5..7)?,
        n(8..10)?,
        n(11..13)?,
        n(14..16)?,
        n(17..19)?,
    );
    let mut rest = &text[19..];
    let mut ms = 0;
    if let Some(frac) = rest.strip_prefix('.') {
        let digits = frac.bytes().take_while(u8::is_ascii_digit).count();
        let first: String = frac[..digits]
            .chars()
            .chain("000".chars())
            .take(3)
            .collect();
        ms = first.parse::<i64>().ok()?;
        rest = &frac[digits..];
    }
    let offset = match rest.as_bytes().first() {
        None | Some(b'Z' | b'z') => 0,
        Some(sign @ (b'+' | b'-')) => {
            let hh = rest.get(1..3)?.parse::<i64>().ok()?;
            let mm = rest.get(rest.len() - 2..)?.parse::<i64>().ok()?;
            let o = (hh * 60 + mm) * 60_000;
            if *sign == b'+' { o } else { -o }
        }
        _ => return None,
    };
    let days = days_from_civil(y, mo, d);
    Some((((days * 24 + h) * 60 + mi) * 60 + s) * 1000 + ms - offset)
}

fn hour_of(record: &Value) -> Option<(i64, u64)> {
    let ms = parse_time(record["timestamp"].as_str()?)?;
    Some((ms, u64::try_from(ms.div_euclid(3_600_000)).ok()?))
}

fn claude_tokens(usage: &Value) -> [u64; 6] {
    let write = count(&usage["cache_creation_input_tokens"]);
    [
        count(&usage["input_tokens"]),
        count(&usage["cache_read_input_tokens"]),
        write,
        count(&usage["cache_creation"]["ephemeral_1h_input_tokens"]).min(write),
        count(&usage["output_tokens"]),
        0,
    ]
}

/// One assistant line. An advisor call inside it runs on another model, so it is a request of its own.
fn claude_line(line: &str) -> Vec<Rec> {
    let Ok(record) = serde_json::from_str::<Value>(line) else {
        return Vec::new();
    };
    let message = &record["message"];
    let model = message["model"].as_str().unwrap_or("");
    if record["type"] != "assistant" || !message["usage"].is_object() || model.is_empty() {
        return Vec::new();
    }
    if model == "<synthetic>" {
        return Vec::new();
    }
    let Some((_, hour)) = hour_of(&record) else {
        return Vec::new();
    };
    let usage = &message["usage"];
    let (id, request) = (message["id"].as_str(), record["requestId"].as_str());
    let key = (id.is_some() || request.is_some())
        .then(|| format!("{}:{}", id.unwrap_or(""), request.unwrap_or("")));
    let fast = usage["speed"] == "fast";
    let mut recs = vec![Rec {
        key: key.clone(),
        hour,
        model: model.to_string(),
        fast,
        tokens: claude_tokens(usage),
    }];
    for (i, advisor) in usage["iterations"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        let model = advisor["model"].as_str().unwrap_or("");
        if advisor["type"] != "advisor_message" || model.is_empty() || model == "<synthetic>" {
            continue;
        }
        recs.push(Rec {
            key: key.as_ref().map(|k| format!("{k}:advisor:{i}")),
            hour,
            model: model.to_string(),
            fast,
            tokens: claude_tokens(advisor),
        });
    }
    recs
}

/// Codex token fields: input (with the cached part), cached, cache write, output (with reasoning), reasoning, total.
type CodexUsage = [u64; 6];

fn codex_usage(v: &Value) -> Option<CodexUsage> {
    let input = v["input_tokens"].as_u64()?;
    let output = v["output_tokens"].as_u64()?;
    let u = [
        input,
        v["cached_input_tokens"].as_u64().unwrap_or(0),
        v["cache_write_input_tokens"].as_u64().unwrap_or(0),
        output,
        v["reasoning_output_tokens"].as_u64().unwrap_or(0),
        v["total_tokens"].as_u64().unwrap_or(input + output),
    ];
    (u[1] + u[2] <= u[0] && u[4] <= u[3] && u[5] >= u[0] + u[3]).then_some(u)
}

/// A fork copies the history of its parent in a burst, with gaps below this. Real work comes later.
const FORK_GAP_MS: i64 = 1000;

/// Codex logs carry the model and the speed only at the start of a turn, so the reader keeps them.
#[derive(Default)]
struct CodexState {
    model: String,
    fast: bool,
    last_total: Option<CodexUsage>,
    last_seen: Option<CodexUsage>,
    forked: bool,
    anchor_ms: i64,
    /// Newer Codex logs each request once as a token_usage_record. Then token_count only repeats it.
    ledger: bool,
    meta: bool,
}

impl CodexState {
    fn rec(&self, u: CodexUsage, hour: u64) -> Rec {
        Rec {
            key: None,
            hour,
            model: self.model.clone(),
            fast: self.fast,
            tokens: [u[0].saturating_sub(u[1] + u[2]), u[1], u[2], 0, u[3], u[4]],
        }
    }

    fn fork_copy(&mut self, ms: i64) -> bool {
        if !self.forked {
            return false;
        }
        if ms - self.anchor_ms < FORK_GAP_MS {
            self.anchor_ms = ms;
            return true;
        }
        self.forked = false;
        self.last_seen = None;
        false
    }

    fn line(&mut self, line: &str) -> Option<Rec> {
        let record: Value = serde_json::from_str(line).ok()?;
        let payload = &record["payload"];
        match record["type"].as_str()? {
            "session_meta" => {
                if self.meta {
                    return None;
                }
                self.meta = true;
                let spawn = &payload["source"]["subagent"]["thread_spawn"]["parent_thread_id"];
                if payload["forked_from_id"].is_string() || spawn.is_string() {
                    self.forked = true;
                    self.anchor_ms = hour_of(&record)?.0;
                }
                return None;
            }
            "turn_context" => {
                self.ledger = false;
                if let Some(model) = payload["model"].as_str() {
                    self.model = model.to_string();
                }
                return None;
            }
            "token_usage_record" => {
                let (ms, hour) = hour_of(&record)?;
                let usage = codex_usage(&payload["usage"])?;
                if self.model.is_empty() || self.fork_copy(ms) {
                    return None;
                }
                if !payload["response_id"]
                    .as_str()
                    .is_some_and(|r| !r.is_empty())
                {
                    return None;
                }
                self.ledger = true;
                return Some(self.rec(usage, hour));
            }
            _ => {}
        }
        match payload["type"].as_str()? {
            "thread_settings_applied" => {
                let tier = payload["thread_settings"]["service_tier"].as_str();
                self.fast = matches!(tier, Some("priority" | "fast"));
                None
            }
            "token_count" => {
                let (ms, hour) = hour_of(&record)?;
                if self.model.is_empty() {
                    return None;
                }
                let info = &payload["info"];
                let last = codex_usage(&info["last_token_usage"]);
                let total = codex_usage(&info["total_token_usage"]);
                if self.fork_copy(ms) || self.ledger {
                    if total.is_some() {
                        self.last_total = total;
                    }
                    return None;
                }
                let before = self.last_total;
                if total.is_some() {
                    self.last_total = total;
                }
                let last = last?;
                if last[0] + last[3] == 0 {
                    self.last_seen = None;
                    return None;
                }
                // Codex writes the same count again when nothing new was used.
                if total.is_some() && total == before {
                    return None;
                }
                if total.is_none() && Some(last) == self.last_seen {
                    return None;
                }
                self.last_seen = Some(last);
                Some(self.rec(last, hour))
            }
            _ => None,
        }
    }
}

fn read_claude(text: &str) -> Vec<Rec> {
    text.lines()
        .filter(|l| l.contains("\"usage\"") && l.contains("\"assistant\""))
        .flat_map(claude_line)
        .collect()
}

const CODEX_MARKS: [&str; 5] = [
    "\"token_count\"",
    "\"token_usage_record\"",
    "\"turn_context\"",
    "\"thread_settings_applied\"",
    "\"session_meta\"",
];

fn read_codex(text: &str) -> Vec<Rec> {
    let mut state = CodexState::default();
    text.lines()
        .filter(|l| CODEX_MARKS.iter().any(|m| l.contains(m)))
        .filter_map(|l| state.line(l))
        .collect()
}

/// A log file read before: its size and time then, the end of its last full line, and its requests.
#[derive(Clone)]
struct Entry {
    size: u64,
    time: u64,
    offset: u64,
    recs: Vec<Rec>,
}

type Seen = HashMap<PathBuf, Entry>;

/// The logs can hold many gigabytes, so each file is read again only when it changed.
static SEEN: Mutex<Option<Seen>> = Mutex::new(None);

fn seen_file() -> Result<PathBuf, String> {
    Ok(state_dir()?.join("token-records.json"))
}

fn rec_json(r: &Rec) -> Value {
    json!([r.key, r.hour, r.model, r.fast, r.tokens])
}

fn rec_of(v: &Value) -> Option<Rec> {
    let t = v[4].as_array()?;
    let mut tokens = [0; 6];
    for (slot, n) in tokens.iter_mut().zip(t) {
        *slot = n.as_u64()?;
    }
    Some(Rec {
        key: v[0].as_str().map(str::to_string),
        hour: v[1].as_u64()?,
        model: v[2].as_str()?.to_string(),
        fast: v[3].as_bool()?,
        tokens,
    })
}

fn load_seen() -> Seen {
    let Some(saved) = seen_file()
        .ok()
        .and_then(|f| fs::read_to_string(f).ok())
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .filter(|v| v["version"] == READ_VERSION)
    else {
        return HashMap::new();
    };
    saved["files"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(path, e)| {
            let recs = e["recs"].as_array()?.iter().filter_map(rec_of).collect();
            let entry = Entry {
                size: e["size"].as_u64()?,
                time: e["time"].as_u64()?,
                offset: e["offset"].as_u64()?,
                recs,
            };
            Some((PathBuf::from(path), entry))
        })
        .collect()
}

fn store_seen(seen: &Seen) -> Result<(), String> {
    let files: Map<String, Value> = seen
        .iter()
        .map(|(path, e)| {
            let recs: Vec<Value> = e.recs.iter().map(rec_json).collect();
            let value = json!({ "size": e.size, "time": e.time, "offset": e.offset, "recs": recs });
            (path.to_string_lossy().into_owned(), value)
        })
        .collect();
    save(
        &seen_file()?,
        &json!({ "version": READ_VERSION, "files": files }).to_string(),
    )
}

/// What to read in one file. A Claude log only grows, so it reads the new lines. Codex keeps the
/// model and the running total from earlier lines, so a changed Codex log is read again in full.
fn plan(seen: &Seen, (path, source, size, time): &LogFile) -> Option<(u64, Vec<Rec>)> {
    let kind = SOURCES[*source].2;
    match seen.get(path) {
        Some(e) if e.size == *size && e.time == *time => None,
        Some(e) if kind == Kind::Claude && *size >= e.size && e.offset <= *size => {
            Some((e.offset, e.recs.clone()))
        }
        _ => Some((0, Vec::new())),
    }
}

fn read_all(files: &[LogFile]) -> Vec<(usize, Vec<Rec>)> {
    let mut lock = SEEN.lock().unwrap_or_else(|p| p.into_inner());
    let seen = lock.get_or_insert_with(load_seen);
    let todo: Vec<(usize, u64, Vec<Rec>)> = files
        .iter()
        .enumerate()
        .filter_map(|(i, f)| plan(seen, f).map(|(from, before)| (i, from, before)))
        .collect();
    let workers = thread::available_parallelism().map_or(4, |n| n.get());
    let chunk = todo.len().div_ceil(workers).max(1);
    let read: Vec<(usize, Entry)> = thread::scope(|scope| {
        let handles: Vec<_> = todo
            .chunks(chunk)
            .map(|part| {
                scope.spawn(move || {
                    part.iter()
                        .filter_map(|(i, from, before)| {
                            let (path, source, size, time) = &files[*i];
                            let (offset, text) = read_lines(path, *from)?;
                            let mut recs = before.clone();
                            recs.extend(match SOURCES[*source].2 {
                                Kind::Claude => read_claude(&text),
                                Kind::Codex => read_codex(&text),
                            });
                            Some((
                                *i,
                                Entry {
                                    size: *size,
                                    time: *time,
                                    offset,
                                    recs,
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
    let changed = !read.is_empty() || seen.len() != files.len();
    for (i, entry) in read {
        seen.insert(files[i].0.clone(), entry);
    }
    seen.retain(|path, _| files.iter().any(|f| &f.0 == path));
    if changed {
        let _ = store_seen(seen);
    }
    files
        .iter()
        .enumerate()
        .map(|(i, f)| {
            (
                i,
                seen.get(&f.0).map(|e| e.recs.clone()).unwrap_or_default(),
            )
        })
        .collect()
}

/// The sums of one hour, provider, model, and speed: tokens, then cost per kind, then cache savings.
#[derive(Default)]
struct Row {
    tokens: [u64; 6],
    cost: Option<[f64; 4]>,
    savings: f64,
}

fn add_rec(row: &mut Row, rec: &Rec, table: &Table) {
    for (sum, n) in row.tokens.iter_mut().zip(rec.tokens) {
        *sum += n;
    }
    let Some(rate) = prices::lookup(table, &rec.model) else {
        row.cost = None;
        return;
    };
    let t = rec.tokens.map(|n| n as f64);
    let r = rate.at(
        rec.tokens[UNCACHED] + rec.tokens[CACHED] + rec.tokens[WRITE],
        rec.fast,
    );
    let write = (t[WRITE] - t[WRITE_1H]) * r.cache_write + t[WRITE_1H] * r.cache_write_1h;
    let cost = [
        t[UNCACHED] * r.input,
        t[CACHED] * r.cache_read,
        write,
        t[OUTPUT] * r.output,
    ];
    // The first record of a row decides if it has a price. A model has a price or not for every record.
    let sum = row.cost.get_or_insert([0.0; 4]);
    for (s, c) in sum.iter_mut().zip(cost) {
        *s += c;
    }
    row.savings += t[CACHED] * (r.input - r.cache_read);
}

fn round(n: f64) -> f64 {
    (n * 1e6).round() / 1e6
}

fn count_tokens(fresh_prices: bool) -> Result<Value, String> {
    let home = home().ok_or("cannot find your home folder")?;
    let since = SystemTime::now() - Duration::from_secs(DAYS * 24 * 60 * 60);
    let mut files: Vec<LogFile> = Vec::new();
    for (i, (id, dir, _)) in SOURCES.iter().enumerate() {
        if !crate::connected::usable(id) {
            continue;
        }
        logs(&home.join(dir), since, i, &mut files);
    }
    let first_hour = nanos(since) / 3_600_000_000_000;
    let read = read_all(&files);
    let (table, prices_at, price_error) = prices::table(fresh_prices);

    // Claude counts each key once, with the largest count of each kind, as a stream can grow.
    let mut keyed: HashMap<(&str, String), (Rec, usize)> = HashMap::new();
    let mut plain: Vec<(Rec, usize)> = Vec::new();
    for (i, recs) in read {
        for rec in recs.into_iter().filter(|r| r.hour >= first_hour) {
            let provider = SOURCES[files[i].1].0;
            match rec.key.clone() {
                Some(key) => {
                    let held = keyed.entry((provider, key)).or_insert((rec.clone(), i));
                    for (h, n) in held.0.tokens.iter_mut().zip(rec.tokens) {
                        *h = (*h).max(n);
                    }
                }
                None => plain.push((rec, i)),
            }
        }
    }
    let mut rows: BTreeMap<(u64, &str, String, bool), Row> = BTreeMap::new();
    // A session is a log file. Claude's subagent logs belong to the session that started them.
    let mut sessions: BTreeMap<usize, Vec<u64>> = BTreeMap::new();
    for (rec, i) in keyed.into_values().chain(plain) {
        let provider = SOURCES[files[i].1].0;
        let row = rows
            .entry((rec.hour, provider, rec.model.clone(), rec.fast))
            .or_default();
        add_rec(row, &rec, &table);
        let name = files[i]
            .0
            .file_name()
            .map(|n| n.to_string_lossy().into_owned());
        if !name.is_some_and(|n| n.starts_with("agent-")) {
            sessions.entry(i).or_default().push(rec.hour);
        }
    }
    let rows: Vec<Value> = rows
        .into_iter()
        .map(|((hour, provider, model, fast), r)| {
            let t = r.tokens;
            json!([
                hour * 3600,
                provider,
                model,
                fast,
                t[UNCACHED],
                t[CACHED],
                t[WRITE],
                t[OUTPUT],
                t[REASONING],
                r.cost.map(|c| c.map(round)),
                round(r.savings),
            ])
        })
        .collect();
    let sessions: Vec<Value> = sessions
        .into_iter()
        .map(|(i, mut hours)| {
            hours.sort_unstable();
            hours.dedup();
            let seconds: Vec<u64> = hours.iter().map(|h| h * 3600).collect();
            json!([SOURCES[files[i].1].0, seconds])
        })
        .collect();
    Ok(json!({
        "days": DAYS,
        "columns": ["hour", "provider", "model", "fast", "uncached", "cached", "cacheWrite",
                    "output", "reasoning", "cost", "savings"],
        "costColumns": ["uncached", "cached", "cacheWrite", "output"],
        "rows": rows,
        "sessions": sessions,
        "pricesAt": prices_at,
        "priceError": price_error,
        "priceSource": "LiteLLM",
    }))
}

fn result_file() -> Result<PathBuf, String> {
    Ok(state_dir()?.join("tokens.json"))
}

/// The saved result at once, when `fresh` is not set and one exists. Else the logs are read again.
pub fn tokens_json(fresh: bool) -> Result<String, String> {
    let file = result_file()?;
    if !fresh
        && let Some(mut saved) = fs::read_to_string(&file)
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
    {
        saved["cached"] = json!(true);
        return Ok(saved.to_string());
    }
    let mut result = count_tokens(false)?;
    result["readAt"] = json!(seconds_now());
    if let Err(e) = save(&file, &result.to_string()) {
        result["saveError"] = json!(e);
    }
    result["cached"] = json!(false);
    Ok(result.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_times() {
        assert_eq!(parse_time("1970-01-01T00:00:01.5Z"), Some(1500));
        assert_eq!(parse_time("2000-03-01T00:00:00Z"), Some(951_868_800_000));
        assert_eq!(parse_time("1970-01-01T05:30:00+05:30"), Some(0));
        assert_eq!(parse_time("not a time"), None);
    }

    #[test]
    fn reads_claude_requests() {
        let line = r#"{"type":"assistant","timestamp":"1970-01-01T02:10:00Z","requestId":"r1","message":{"id":"m1","model":"claude-opus-4-5","usage":{"input_tokens":10,"cache_read_input_tokens":200,"cache_creation_input_tokens":30,"cache_creation":{"ephemeral_1h_input_tokens":5},"output_tokens":40,"iterations":[{"type":"advisor_message","model":"claude-haiku-4-5","input_tokens":3,"output_tokens":4}]}}}"#;
        let recs = read_claude(line);
        assert_eq!(recs.len(), 2);
        assert_eq!(recs[0].hour, 2);
        assert_eq!(recs[0].key.as_deref(), Some("m1:r1"));
        assert_eq!(recs[0].tokens, [10, 200, 30, 5, 40, 0]);
        assert_eq!(recs[1].model, "claude-haiku-4-5");
        let synthetic = line.replace("claude-opus-4-5", "<synthetic>");
        assert!(read_claude(&synthetic).is_empty());
    }

    #[test]
    fn reads_codex_turns_once() {
        let log = [
            r#"{"type":"session_meta","timestamp":"1970-01-01T00:00:00Z","payload":{"id":"s"}}"#,
            r#"{"type":"turn_context","timestamp":"1970-01-01T00:00:01Z","payload":{"model":"gpt-5-codex"}}"#,
            r#"{"type":"event_msg","timestamp":"1970-01-01T00:00:02Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":100,"cached_input_tokens":60,"output_tokens":20,"reasoning_output_tokens":5,"total_tokens":120},"total_token_usage":{"input_tokens":100,"cached_input_tokens":60,"output_tokens":20,"reasoning_output_tokens":5,"total_tokens":120}}}}"#,
            r#"{"type":"event_msg","timestamp":"1970-01-01T00:00:03Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":100,"cached_input_tokens":60,"output_tokens":20,"reasoning_output_tokens":5,"total_tokens":120},"total_token_usage":{"input_tokens":100,"cached_input_tokens":60,"output_tokens":20,"reasoning_output_tokens":5,"total_tokens":120}}}}"#,
        ]
        .join("\n");
        let recs = read_codex(&log);
        assert_eq!(recs.len(), 1);
        assert_eq!(recs[0].tokens, [40, 60, 0, 0, 20, 5]);
        assert_eq!(recs[0].model, "gpt-5-codex");
    }

    #[test]
    fn skips_the_copied_history_of_a_fork() {
        let log = [
            r#"{"type":"session_meta","timestamp":"1970-01-01T00:00:00Z","payload":{"id":"s","forked_from_id":"p"}}"#,
            r#"{"type":"turn_context","timestamp":"1970-01-01T00:00:00.010Z","payload":{"model":"gpt-5"}}"#,
            r#"{"type":"event_msg","timestamp":"1970-01-01T00:00:00.020Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":9,"output_tokens":1,"total_tokens":10},"total_token_usage":{"input_tokens":9,"output_tokens":1,"total_tokens":10}}}}"#,
            r#"{"type":"event_msg","timestamp":"1970-01-01T00:00:09Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":5,"output_tokens":2,"total_tokens":7},"total_token_usage":{"input_tokens":14,"output_tokens":3,"total_tokens":17}}}}"#,
        ]
        .join("\n");
        let recs = read_codex(&log);
        assert_eq!(recs.len(), 1);
        assert_eq!(recs[0].tokens[UNCACHED], 5);
    }
}
