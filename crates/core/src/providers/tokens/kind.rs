use super::*;

pub const DAYS: u64 = 30;
pub const READ_VERSION: u64 = 2;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Claude,
    Codex,
}

pub const SOURCES: [(&str, &str, Kind); 3] = [
    ("claude", ".claude/projects", Kind::Claude),
    ("codex", ".codex/sessions", Kind::Codex),
    ("codex", ".codex/archived_sessions", Kind::Codex),
];

pub const UNCACHED: usize = 0;
pub const CACHED: usize = 1;
pub const WRITE: usize = 2;
pub const WRITE_1H: usize = 3;
pub const OUTPUT: usize = 4;
pub const REASONING: usize = 5;

#[derive(Clone, Debug, PartialEq)]
pub struct Rec {
    pub key: Option<String>,
    pub hour: u64,
    pub model: String,
    pub fast: bool,
    pub tokens: [u64; 6],
}

pub fn count(v: &Value) -> u64 {
    v.as_f64()
        .filter(|n| n.is_finite() && *n > 0.0)
        .map_or(0, |n| n as u64)
}

pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn parse_time(text: &str) -> Option<i64> {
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

pub fn hour_of(record: &Value) -> Option<(i64, u64)> {
    let ms = parse_time(record["timestamp"].as_str()?)?;
    Some((ms, u64::try_from(ms.div_euclid(3_600_000)).ok()?))
}

pub fn claude_tokens(usage: &Value) -> [u64; 6] {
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

pub fn claude_line(line: &str) -> Vec<Rec> {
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

pub type CodexUsage = [u64; 6];

pub fn codex_usage(v: &Value) -> Option<CodexUsage> {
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

pub const FORK_GAP_MS: i64 = 1000;

#[derive(Default)]
pub struct CodexState {
    pub model: String,
    pub fast: bool,
    pub last_total: Option<CodexUsage>,
    pub id: Option<String>,
    pub forked: bool,
    pub anchor_ms: i64,
    pub ledger: bool,
    pub meta: bool,
}

impl CodexState {
    pub fn rec(&self, u: CodexUsage, hour: u64) -> Rec {
        Rec {
            key: None,
            hour,
            model: self.model.clone(),
            fast: self.fast,
            tokens: [u[0].saturating_sub(u[1] + u[2]), u[1], u[2], 0, u[3], u[4]],
        }
    }

    pub fn fork_copy(&mut self, ms: i64) -> bool {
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

    pub fn line(&mut self, line: &str) -> Option<Rec> {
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

pub fn read_claude(text: &str) -> Vec<Rec> {
    text.lines()
        .filter(|l| l.contains("\"usage\"") && l.contains("\"assistant\""))
        .flat_map(claude_line)
        .collect()
}

pub const CODEX_MARKS: [&str; 5] = [
    "\"token_count\"",
    "\"token_usage_record\"",
    "\"turn_context\"",
    "\"thread_settings_applied\"",
    "\"session_meta\"",
];

pub fn read_codex(text: &str) -> Vec<Rec> {
    let mut state = CodexState::default();
    text.lines()
        .filter(|l| CODEX_MARKS.iter().any(|m| l.contains(m)))
        .filter_map(|l| state.line(l))
        .collect()
}

#[derive(Clone)]
pub struct Entry {
    pub size: u64,
    pub time: u64,
    pub offset: u64,
    pub recs: Vec<Rec>,
}

pub type Seen = HashMap<PathBuf, Entry>;

pub static SEEN: Mutex<Option<Seen>> = Mutex::new(None);

pub fn seen_file() -> Result<PathBuf, String> {
    Ok(state_dir()?.join("token-records.json"))
}

pub fn rec_json(r: &Rec) -> Value {
    json!([r.key, r.hour, r.model, r.fast, r.tokens])
}

pub fn rec_of(v: &Value) -> Option<Rec> {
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
