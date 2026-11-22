//! Limit resets, the same way as T3 Code: some plans bank a few resets that clear a used limit.
//! Codex reads and uses them through `codex app-server`. The Claude CLI has no request for them, so
//! the page reads the Claude sign-in token on this computer and asks api.anthropic.com, as the CLI
//! does. The token goes only to api.anthropic.com, through curl stdin. The page never saves or shows it.

use crate::limits::{ask, limits_json, saved_entry};
use crate::providers::{find_bin, run_capped, version};
use crate::setup::home;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const API: &str = "https://api.anthropic.com";
const PROGRAM: &str = "cedar_ember";

/// Claude Code's own kinds of reset, in the order that the page shows them.
const KINDS: [(&str, &str, &str); 4] = [
    ("session", "5-hour reset", "Refills your 5-hour limit."),
    ("weekly", "Weekly reset", "Refills your weekly limit."),
    (
        "fable",
        "Fable reset",
        "Refills your Fable allowance and gives back what Fable used on your weekly limit. It doesn't reset your whole week.",
    ),
    (
        "full",
        "Full reset",
        "Refills your 5-hour and weekly limits.",
    ),
];

/// A grant that gives back weekly use is a Fable reset, else its declared type, else what it clears.
fn claude_kind(grant: &Value) -> &'static str {
    if grant["gives_back_weekly"] == true {
        return "fable";
    }
    match grant["type"].as_str() {
        Some("session") => return "session",
        Some("weekly") => return "weekly",
        Some("full") => return "full",
        _ => {}
    }
    let clears: Vec<&str> = grant["clears"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let session = clears.contains(&"five_hour");
    let other = clears.iter().any(|c| *c != "five_hour");
    match (session, other) {
        (true, false) => "session",
        (false, true) => "weekly",
        _ => "full",
    }
}

fn valid_grant(id: &str) -> bool {
    (1..=40).contains(&id.len())
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "_-".contains(c))
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

/// Seconds since 1970 of a full ISO time such as 2026-11-21T11:00:00.36+00:00. None for any other text.
fn iso_seconds(text: &str) -> Option<i64> {
    let b = text.as_bytes();
    let num = |from: usize, to: usize| -> Option<i64> {
        let part = text.get(from..to)?;
        part.bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| part.parse().ok())?
    };
    if b.len() < 20
        || b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b'T'
        || b[13] != b':'
        || b[16] != b':'
    {
        return None;
    }
    let (year, month, day) = (num(0, 4)?, num(5, 7)?, num(8, 10)?);
    let (hour, minute, second) = (num(11, 13)?, num(14, 16)?, num(17, 19)?);
    let month_days =
        days_from_civil(year + month / 12, month % 12 + 1, 1) - days_from_civil(year, month, 1);
    if !(1..=12).contains(&month)
        || day < 1
        || day > month_days
        || hour > 23
        || minute > 59
        || second > 60
    {
        return None;
    }
    let mut rest = &text[19..];
    if let Some(fraction) = rest.strip_prefix('.') {
        let digits = fraction.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            return None;
        }
        rest = &fraction[digits..];
    }
    let offset = match rest {
        "Z" => 0,
        _ if rest.len() == 6 && rest.as_bytes()[3] == b':' => {
            let sign = match rest.as_bytes()[0] {
                b'+' => 1,
                b'-' => -1,
                _ => return None,
            };
            let hours: i64 = rest.get(1..3)?.parse().ok()?;
            let minutes: i64 = rest.get(4..6)?.parse().ok()?;
            sign * (hours * 3600 + minutes * 60)
        }
        _ => return None,
    };
    Some(days_from_civil(year, month, day) * 86_400 + hour * 3600 + minute * 60 + second - offset)
}

fn now_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// The Claude resets that can be used now. As in T3: no count and no buttons without a next grant.
/// `items` lists each grant with its end, so the page can show until when each one is good.
fn claude_resets(block: &Value, now: i64) -> Value {
    if block["eligible"] != true {
        return Value::Null;
    }
    let live: Vec<&Value> = block["grants"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|g| {
            g["id"].as_str().is_some_and(valid_grant)
                && g["resets_left"].as_u64().is_some()
                && g["paused"] != true
                && g["usable_now"] == true
                && (g["ends_at"].is_null()
                    || g["ends_at"]
                        .as_str()
                        .and_then(iso_seconds)
                        .is_some_and(|at| at > now))
        })
        .collect();
    let next = block["next_grant_id"]
        .as_str()
        .and_then(|id| live.iter().find(|g| g["id"] == id));
    let Some(next) = next else {
        return json!({ "count": 0 });
    };
    let left = |g: &Value| g["resets_left"].as_u64().unwrap_or(0);
    let options: Vec<Value> = KINDS
        .iter()
        .filter_map(|(kind, label, description)| {
            let grants: Vec<&&Value> = live
                .iter()
                .filter(|g| left(g) > 0 && claude_kind(g) == *kind)
                .collect();
            let target = grants.first()?;
            Some(json!({ "id": target["id"], "label": label, "description": description,
                         "count": grants.iter().map(|g| left(g)).sum::<u64>(), "expiresAt": target["ends_at"] }))
        })
        .collect();
    let items: Vec<Value> = live
        .iter()
        .filter(|g| left(g) > 0)
        .map(|g| {
            let label = KINDS
                .iter()
                .find(|(kind, ..)| *kind == claude_kind(g))
                .map_or("Reset", |k| k.1);
            json!({ "label": label, "count": left(g), "expiresAt": g["ends_at"] })
        })
        .collect();
    json!({ "count": live.iter().map(|g| left(g)).sum::<u64>(), "next": next["id"],
            "nextExpiresAt": next["ends_at"], "options": options, "items": items })
}

/// The Claude sign-in token. macOS keeps it in the Keychain, Linux in ~/.claude/.credentials.json.
fn claude_token() -> Result<String, String> {
    let text = if cfg!(target_os = "macos") {
        let mut c = Command::new("/usr/bin/security");
        c.args([
            "find-generic-password",
            "-s",
            "Claude Code-credentials",
            "-w",
        ]);
        let (ok, text) = run_capped(&mut c, Duration::from_secs(10))?;
        if !ok {
            return Err("Claude could not read its login.".to_string());
        }
        text
    } else {
        let file = home()
            .ok_or("Claude could not read its login.")?
            .join(".claude/.credentials.json");
        fs::read_to_string(file).unwrap_or_else(|_| "{}".to_string())
    };
    let value: Value =
        serde_json::from_str(text.trim()).map_err(|_| "Claude could not read its login.")?;
    value["claudeAiOauth"]["accessToken"]
        .as_str()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .ok_or_else(|| "Sign in to Claude again to redeem resets.".to_string())
}

fn claude_organization() -> Result<String, String> {
    let file = home()
        .ok_or("Claude could not read its account.")?
        .join(".claude.json");
    let text = fs::read_to_string(file).unwrap_or_else(|_| "{}".to_string());
    let value: Value =
        serde_json::from_str(&text).map_err(|_| "Claude could not read its account.")?;
    value["oauthAccount"]["organizationUuid"]
        .as_str()
        .map(str::trim)
        .filter(|o| !o.is_empty() && o.chars().all(|c| c.is_ascii_hexdigit() || c == '-'))
        .map(str::to_string)
        .ok_or_else(|| "Sign in to Claude again to redeem resets.".to_string())
}

/// Calls api.anthropic.com with the Claude token. curl reads the headers from stdin, so the token
/// is in no process argument list. Gives the HTTP status and the body, or None when no answer came.
fn claude_api(token: &str, path: &str, body: Option<&Value>, seconds: u32) -> Option<(u16, Value)> {
    let bin = find_bin("claude")?;
    let cli = version(&bin)
        .and_then(|v| v.split_whitespace().next().map(str::to_string))
        .unwrap_or_else(|| "0".to_string());
    let mut c = Command::new("curl");
    c.args([
        "-sS",
        "--proto",
        "=https",
        "--max-time",
        &seconds.to_string(),
        "-H",
        "@-",
        "-w",
        "\n%{http_code}",
    ]);
    if let Some(body) = body {
        c.args(["-X", "POST", "--data-binary", &body.to_string()]);
    }
    c.arg(format!("{API}{path}"));
    let mut child = c
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let headers = format!(
        "Authorization: Bearer {token}\nanthropic-beta: oauth-2025-04-20\nuser-agent: claude-cli/{cli} (external, cli)\nContent-Type: application/json\n"
    );
    let wrote = child.stdin.take()?.write_all(headers.as_bytes());
    let out = child.wait_with_output().ok()?;
    wrote.ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let (body, status) = text.rsplit_once('\n')?;
    let status: u16 = status.trim().parse().ok().filter(|s| *s > 0)?;
    Some((status, serde_json::from_str(body).unwrap_or(Value::Null)))
}

/// The Claude resets, read with the limits. A failed read shows no resets, as in T3.
pub fn claude_credits() -> Value {
    let Ok(token) = claude_token() else {
        return Value::Null;
    };
    match claude_api(
        &token,
        "/api/oauth/usage?cedar_ember=1&skip_spend=1",
        None,
        10,
    ) {
        Some((200, body)) => claude_resets(&body["cedar_ember"], now_seconds()),
        _ => Value::Null,
    }
}

/// The Codex resets from `account/rateLimits/read`: the count, the next end, and each reset with its end.
pub fn codex_credits(result: &Value) -> Value {
    let summary = &result["rateLimitResetCredits"];
    if summary.is_null() {
        return Value::Null;
    }
    let mut items: Vec<Value> = summary["credits"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["status"] == "available")
        .map(|c| json!({ "label": c["title"].as_str().unwrap_or("Reset credit"), "count": 1, "expiresAt": c["expiresAt"] }))
        .collect();
    items.sort_by_key(|c| c["expiresAt"].as_u64().unwrap_or(u64::MAX));
    json!({ "count": summary["availableCount"].as_u64().unwrap_or(0),
            "nextExpiresAt": items.iter().find_map(|c| c["expiresAt"].as_u64()), "items": items })
}

/// A random version 4 UUID, as T3 uses for each reset attempt.
fn uuid() -> Result<String, String> {
    let mut b = [0u8; 16];
    File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut b))
        .map_err(|e| format!("cannot make a request id: {e}"))?;
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let hex: String = b.iter().map(|x| format!("{x:02x}")).collect();
    Ok(format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    ))
}

/// A reset failure, and whether the provider gave an answer. With no answer, the next try sends
/// the same request id, so the provider cannot use two resets for one click.
struct Failure {
    message: String,
    settled: bool,
}

fn settled(message: &str) -> Failure {
    Failure {
        message: message.to_string(),
        settled: true,
    }
}

fn unsettled(message: &str) -> Failure {
    Failure {
        message: message.to_string(),
        settled: false,
    }
}

/// One request id for each account until the provider answers. The lock also lets one reset run at a time.
static PENDING: Mutex<Option<HashMap<&'static str, String>>> = Mutex::new(None);

fn claude_reset(grant: &str, request: &str) -> Result<&'static str, Failure> {
    let token = claude_token().map_err(|e| settled(&e))?;
    let organization = claude_organization().map_err(|e| settled(&e))?;
    let body = json!({ "program": PROGRAM, "grant_id": grant, "request_id": request });
    let failed = "Claude could not redeem the reset.";
    let (status, answer) = claude_api(
        &token,
        &format!("/api/organizations/{organization}/reset_rate_limits"),
        Some(&body),
        25,
    )
    .ok_or_else(|| unsettled(failed))?;
    match status {
        429 => return Err(settled("Claude is rate limiting resets. Try again soon.")),
        401 | 403 => return Err(settled("Sign in to Claude again to redeem resets.")),
        200..=299 => {}
        _ => return Err(unsettled(failed)),
    }
    match answer["result"].as_str() {
        Some("reset") => Ok("reset"),
        Some("not_limited") => Ok("nothingToReset"),
        Some("already_used") => Ok("alreadyRedeemed"),
        Some("ineligible") => Ok("noCredit"),
        Some("cooldown") => Err(settled("Claude resets are cooling down. Try again later.")),
        Some("unavailable") => Err(unsettled(
            "Claude could not confirm the reset. If you are still limited in a moment, try again.",
        )),
        _ => Err(unsettled(failed)),
    }
}

/// Codex picks the next reset itself, as no credit id is sent.
fn codex_reset(request: &str) -> Result<&'static str, Failure> {
    let failed = || unsettled("Codex could not redeem the reset credit.");
    let bin = find_bin("codex").ok_or_else(failed)?;
    let reply = ask(
        &bin,
        &["app-server"],
        &[
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize",
                    "params": { "clientInfo": { "name": "whystack-ui", "version": env!("CARGO_PKG_VERSION") } } }),
            json!({ "jsonrpc": "2.0", "method": "initialized" }),
            json!({ "jsonrpc": "2.0", "id": 2, "method": "account/rateLimitResetCredit/consume",
                    "params": { "idempotencyKey": request } }),
        ],
        |v| v["id"] == 2,
    )
    .map_err(|_| failed())?;
    match reply["result"]["outcome"].as_str() {
        Some("reset") => Ok("reset"),
        Some("nothingToReset") => Ok("nothingToReset"),
        Some("noCredit") => Ok("noCredit"),
        Some("alreadyRedeemed") => Ok("alreadyRedeemed"),
        _ => Err(failed()),
    }
}

/// After a reset, reads the limits again until a read works: at most 4 reads, 1, 2, and 4 s apart.
fn confirm(id: &str) -> Option<Value> {
    for wait in [0, 1, 2, 4] {
        thread::sleep(Duration::from_secs(wait));
        let entry: Value = limits_json(Some(id), true)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())?;
        if entry["stale"].is_null() && entry["error"].is_null() {
            return Some(entry);
        }
    }
    None
}

/// Uses one reset. For Claude the page can name a kind of reset that the last read listed, else the
/// next one. For Codex the provider picks.
pub fn reset_json(body: &str) -> Result<String, String> {
    let request: Value = serde_json::from_str(body).map_err(|_| "bad request")?;
    let id = request["id"].as_str().ok_or("no provider")?;
    let resets = saved_entry(id)
        .map(|e| e["resets"].clone())
        .unwrap_or(Value::Null);
    let (account, name): (&'static str, &str) = match id {
        "claude" => ("claude", "Claude"),
        "codex" => ("codex", "Codex"),
        _ => return Err("no such provider".to_string()),
    };
    let grant = if id == "claude" {
        let listed = |credit: &str| {
            resets["options"]
                .as_array()
                .is_some_and(|list| list.iter().any(|o| o["id"] == credit))
        };
        match request["credit"].as_str() {
            Some(credit) if listed(credit) => Some(credit.to_string()),
            Some(_) => None,
            None => resets["next"].as_str().map(str::to_string),
        }
    } else {
        None
    };
    if id == "claude" && grant.is_none() {
        return Ok(json!({ "outcome": "noCredit" }).to_string());
    }
    let mut pending = PENDING.lock().unwrap_or_else(|p| p.into_inner());
    let keys = pending.get_or_insert_with(HashMap::new);
    let key = match keys.get(account) {
        Some(key) => key.clone(),
        None => uuid()?,
    };
    keys.insert(account, key.clone());
    let result = match &grant {
        Some(grant) => claude_reset(grant, &key),
        None => codex_reset(&key),
    };
    let outcome = match result {
        Ok(outcome) => outcome,
        Err(failure) => {
            if failure.settled {
                keys.remove(account);
            }
            return Err(failure.message);
        }
    };
    keys.remove(account);
    drop(pending);
    if outcome != "reset" {
        return Ok(json!({ "outcome": outcome }).to_string());
    }
    match confirm(id) {
        Some(limits) => Ok(json!({ "outcome": outcome, "limits": limits }).to_string()),
        None => Err(format!(
            "The reset was applied, but {name} could not confirm the new limits. Refresh to check."
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_iso_times() {
        assert_eq!(iso_seconds("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(
            iso_seconds("2026-11-21T11:00:00.368555+00:00"),
            Some(1_795_258_800)
        );
        assert_eq!(
            iso_seconds("2026-11-21T12:00:00+01:00"),
            Some(1_795_258_800)
        );
        assert_eq!(iso_seconds("2026-02-30T00:00:00Z"), None);
        assert_eq!(iso_seconds("2026-11-21"), None);
    }

    #[test]
    fn groups_claude_resets() {
        let block = json!({ "eligible": true, "next_grant_id": "g1", "grants": [
            { "id": "g1", "resets_left": 2, "usable_now": true, "clears": ["five_hour"], "ends_at": "2099-01-01T00:00:00Z" },
            { "id": "g2", "resets_left": 1, "usable_now": true, "clears": ["five_hour"] },
            { "id": "g3", "resets_left": 1, "usable_now": true, "gives_back_weekly": true },
            { "id": "g4", "resets_left": 1, "usable_now": true, "type": "full", "ends_at": "2000-01-01T00:00:00Z" },
            { "id": "g5", "resets_left": 1, "usable_now": false, "type": "full" },
            { "id": "BAD ID", "resets_left": 1, "usable_now": true }
        ]});
        let out = claude_resets(&block, 1_795_000_000);
        assert_eq!(out["count"], 4);
        assert_eq!(out["next"], "g1");
        assert_eq!(out["options"][0]["label"], "5-hour reset");
        assert_eq!(out["options"][0]["count"], 3);
        assert_eq!(out["options"][1]["label"], "Fable reset");
        assert_eq!(out["items"].as_array().map(Vec::len), Some(3));
        let no_next = json!({ "eligible": true, "grants": block["grants"] });
        assert_eq!(
            claude_resets(&no_next, 1_795_000_000),
            json!({ "count": 0 })
        );
    }

    #[test]
    fn lists_each_codex_reset() {
        let result = json!({ "rateLimitResetCredits": { "availableCount": 2, "credits": [
            { "id": "rc_1", "status": "available", "title": "Full reset", "expiresAt": 9 },
            { "id": "rc_2", "status": "redeemed", "expiresAt": 1 },
            { "id": "rc_3", "status": "available", "title": "Full reset", "expiresAt": 5 }
        ]}});
        let out = codex_credits(&result);
        assert_eq!(out["count"], 2);
        assert_eq!(out["nextExpiresAt"], 5);
        assert_eq!(out["items"][0]["expiresAt"], 5);
        assert_eq!(out["items"][1]["expiresAt"], 9);
    }

    #[test]
    fn makes_v4_uuids() {
        let id = uuid().unwrap();
        assert_eq!(id.len(), 36);
        assert_eq!(&id[14..15], "4");
    }
}
