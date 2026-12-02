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
const READ_VERSION: u64 = 2;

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

const UNCACHED: usize = 0;
const CACHED: usize = 1;
const WRITE: usize = 2;
const WRITE_1H: usize = 3;
const OUTPUT: usize = 4;
const REASONING: usize = 5;

#[derive(Clone, Debug, PartialEq)]
struct Rec {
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

const FORK_GAP_MS: i64 = 1000;

#[derive(Default)]
struct CodexState {
    model: String,
    fast: bool,
    last_total: Option<CodexUsage>,
    id: Option<String>,
    forked: bool,
    anchor_ms: i64,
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
                self.id = payload["id"].as_str().map(str::to_string);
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
                let copied = match (payload["thread_id"].as_str(), &self.id) {
                    (Some(thread), Some(id)) => thread != id,
                    _ => self.fork_copy(ms),
                };
                if self.model.is_empty() || copied {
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
                if last[0] + last[3] == 0 || (total.is_some() && total == before) {
                    return None;
                }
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

#[derive(Clone)]
struct Entry {
    size: u64,
    time: u64,
    offset: u64,
    recs: Vec<Rec>,
}

type Seen = HashMap<PathBuf, Entry>;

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

#[derive(Default)]
struct Row {
    tokens: [u64; 6],
    cost: Option<[Option<f64>; 4]>,
    savings: Option<f64>,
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
    let part = |n: f64, rate: Option<f64>| {
        if n > 0.0 {
            rate.map(|r| n * r)
        } else {
            Some(0.0)
        }
    };
    let write = part(t[WRITE] - t[WRITE_1H], r.cache_write)
        .zip(part(t[WRITE_1H], r.cache_write_1h))
        .map(|(a, b)| a + b);
    let cost = [
        Some(t[UNCACHED] * r.input),
        part(t[CACHED], r.cache_read),
        write,
        Some(t[OUTPUT] * r.output),
    ];
    if row.cost.is_none() {
        row.cost = Some([Some(0.0); 4]);
        row.savings = Some(0.0);
    }
    for (s, c) in row.cost.iter_mut().flatten().zip(cost) {
        *s = s.zip(c).map(|(a, b)| a + b);
    }
    let saved = part(t[CACHED], r.cache_read.map(|c| r.input - c));
    row.savings = row.savings.zip(saved).map(|(a, b)| a + b);
}

fn once<'a>(read: impl Iterator<Item = (usize, &'a str, Vec<Rec>)>) -> Vec<(Rec, usize)> {
    let mut keyed: HashMap<(&str, String), (Rec, usize)> = HashMap::new();
    let mut plain: Vec<(Rec, usize)> = Vec::new();
    for (i, provider, recs) in read {
        for rec in recs {
            match rec.key.clone() {
                Some(key) => {
                    let held = keyed.entry((provider, key)).or_insert((rec.clone(), i));
                    if size(&rec) > size(&held.0) {
                        *held = (rec, i);
                    }
                }
                None => plain.push((rec, i)),
            }
        }
    }
    keyed.into_values().chain(plain).collect()
}

fn size(rec: &Rec) -> u64 {
    rec.tokens[UNCACHED] + rec.tokens[CACHED] + rec.tokens[WRITE] + rec.tokens[OUTPUT]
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

    let recs = read.into_iter().map(|(i, recs)| {
        let recs = recs.into_iter().filter(|r| r.hour >= first_hour).collect();
        (i, SOURCES[files[i].1].0, recs)
    });
    let mut rows: BTreeMap<(u64, &str, String, bool), Row> = BTreeMap::new();
    let mut sessions: BTreeMap<usize, Vec<u64>> = BTreeMap::new();
    for (rec, i) in once(recs) {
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
                r.cost.map(|c| c.map(|n| n.map(round))),
                r.savings.map(round),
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

    fn priced(rates: Value) -> Row {
        let table = prices::parse(&json!({ "m": rates }));
        let mut row = Row::default();
        let rec = Rec {
            hour: 0,
            key: None,
            model: "m".into(),
            fast: false,
            tokens: [100, 1000, 300, 200, 50, 0],
        };
        add_rec(&mut row, &rec, &table);
        row
    }

    #[test]
    fn leaves_a_cost_empty_without_its_rate() {
        let all = json!({
            "input_cost_per_token": 1.0, "output_cost_per_token": 2.0,
            "cache_read_input_token_cost": 0.1, "cache_creation_input_token_cost": 1.25,
            "cache_creation_input_token_cost_above_1hr": 2.0
        });
        let row = priced(all.clone());
        assert_eq!(
            row.cost,
            Some([Some(100.0), Some(100.0), Some(525.0), Some(100.0)])
        );
        assert_eq!(row.savings, Some(900.0));

        let mut no_1h = all.clone();
        no_1h
            .as_object_mut()
            .map(|o| o.remove("cache_creation_input_token_cost_above_1hr"));
        let row = priced(no_1h);
        assert_eq!(
            row.cost,
            Some([Some(100.0), Some(100.0), None, Some(100.0)])
        );
        assert_eq!(row.savings, Some(900.0));

        let mut no_read = all;
        no_read
            .as_object_mut()
            .map(|o| o.remove("cache_read_input_token_cost"));
        let row = priced(no_read);
        assert_eq!(
            row.cost,
            Some([Some(100.0), None, Some(525.0), Some(100.0)])
        );
        assert_eq!(row.savings, None);
    }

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
    fn claude(at: &str, usage: &str) -> String {
        format!(
            r#"{{"type":"assistant","timestamp":"{at}","requestId":"r1","message":{{"id":"m1","model":"claude-opus-4-5","usage":{usage}}}}}"#
        )
    }

    #[test]
    fn counts_a_resumed_claude_message_once() {
        let full = r#"{"input_tokens":2,"cache_read_input_tokens":900,"cache_creation_input_tokens":30,"output_tokens":70}"#;
        let zero = r#"{"input_tokens":0,"cache_read_input_tokens":0,"cache_creation_input_tokens":0,"output_tokens":0}"#;
        let first = [
            claude("1970-01-01T00:00:01Z", full),
            claude("1970-01-01T00:00:02Z", full),
        ]
        .join("\n");
        let resumed = [
            claude("1970-01-01T00:00:01Z", full),
            claude("1970-01-01T00:00:02Z", zero),
        ]
        .join("\n");
        let read = vec![
            (0, "claude", read_claude(&first)),
            (1, "claude", read_claude(&resumed)),
        ];
        let recs = once(read.into_iter());
        assert_eq!(recs.len(), 1);
        assert_eq!(recs[0].0.tokens, [2, 900, 30, 0, 70, 0]);
    }

    #[test]
    fn skips_fork_copies_by_thread_id() {
        let usage = |n: u64| {
            format!(
                r#"{{"input_tokens":{n},"output_tokens":1,"total_tokens":{}}}"#,
                n + 1
            )
        };
        let record = |at: &str, thread: &str, n: u64| {
            format!(
                r#"{{"type":"token_usage_record","timestamp":"{at}","payload":{{"response_id":"x","thread_id":"{thread}","usage":{}}}}}"#,
                usage(n)
            )
        };
        let log = [
            r#"{"type":"session_meta","timestamp":"1970-01-01T00:00:00Z","payload":{"id":"c","forked_from_id":"p"}}"#.to_string(),
            r#"{"type":"turn_context","timestamp":"1970-01-01T00:00:00.010Z","payload":{"model":"gpt-5"}}"#.to_string(),
            record("1970-01-01T00:00:00.020Z", "p", 9),
            record("1970-01-01T00:00:00.300Z", "c", 5),
            record("1970-01-01T00:00:09Z", "c", 4),
        ]
        .join("\n");
        let recs = read_codex(&log);
        let counts: Vec<u64> = recs.iter().map(|r| r.tokens[UNCACHED]).collect();
        assert_eq!(counts, [5, 4]);
    }

    #[test]
    fn counts_two_equal_codex_requests() {
        let count = |at: &str, total: Option<u64>| {
            let total = total.map_or(String::new(), |t| {
                format!(
                    r#","total_token_usage":{{"input_tokens":{t},"output_tokens":0,"total_tokens":{t}}}"#
                )
            });
            format!(
                r#"{{"type":"event_msg","timestamp":"{at}","payload":{{"type":"token_count","info":{{"last_token_usage":{{"input_tokens":10,"output_tokens":0,"total_tokens":10}}{total}}}}}}}"#
            )
        };
        let start = r#"{"type":"turn_context","timestamp":"1970-01-01T00:00:00Z","payload":{"model":"gpt-5"}}"#;
        let with_total = [
            start.to_string(),
            count("1970-01-01T00:00:01Z", Some(10)),
            count("1970-01-01T00:00:02Z", Some(10)),
            count("1970-01-01T00:00:03Z", Some(20)),
        ]
        .join("\n");
        assert_eq!(read_codex(&with_total).len(), 2);
        let without_total = [
            start.to_string(),
            count("1970-01-01T00:00:01Z", None),
            count("1970-01-01T00:00:02Z", None),
        ]
        .join("\n");
        assert_eq!(read_codex(&without_total).len(), 2);
    }
}
