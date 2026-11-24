//! Plan usage limits, such as the 5-hour and weekly windows, as each agent CLI reports them.
//! The page asks the CLI, so it never reads a token. Neither request sends a prompt or costs usage.

use crate::mac::state_dir;
use crate::providers::{find_bin, save, seconds_now};
use crate::setup::home;
use serde_json::{Map, Value, json};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

const LIMIT: Duration = Duration::from_secs(30);
/// The providers that report plan limits, in page order.
const LIST: [(&str, &str); 3] = [
    ("claude", "Claude Code"),
    ("codex", "Codex"),
    ("muse", "Muse Code"),
];
/// A saved read this new is good enough, so a visit does not start a CLI each time.
const MAX_AGE: u64 = 5 * 60;
/// A Codex log this new holds the current limits. An older one can miss use on other computers.
const LOG_AGE: Duration = Duration::from_secs(60 * 60);
/// The end of a log holds the last turn, and its limits.
const LOG_TAIL: u64 = 1024 * 1024;
/// Two reads at the same time must not both write the saved file.
static SAVED: Mutex<()> = Mutex::new(());

/// Starts a CLI that speaks JSON lines on stdio, sends the requests, and gives the first reply that
/// `wanted` accepts. Then it stops the CLI.
pub fn ask(
    bin: &Path,
    args: &[&str],
    requests: &[Value],
    wanted: impl Fn(&Value) -> bool,
) -> Result<Value, String> {
    ask_in(None, bin, args, requests, wanted)
}

/// As `ask`, but the CLI starts in `dir`, so it reads the settings of that project.
pub fn ask_in(
    dir: Option<&Path>,
    bin: &Path,
    args: &[&str],
    requests: &[Value],
    wanted: impl Fn(&Value) -> bool,
) -> Result<Value, String> {
    let mut command = Command::new(bin);
    if let Some(dir) = dir {
        command.current_dir(dir);
    }
    let mut child = command
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot start the CLI: {e}"))?;
    let stdout = child.stdout.take().expect("stdout is piped");
    let (send, receive) = mpsc::channel();
    thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if send.send(line).is_err() {
                break;
            }
        }
    });
    let result = (|| {
        let mut stdin = child.stdin.take().expect("stdin is piped");
        for request in requests {
            writeln!(stdin, "{request}").map_err(|e| format!("cannot write to the CLI: {e}"))?;
        }
        // Stdin stays open: a CLI in stream mode stops when its input ends.
        let start = Instant::now();
        loop {
            let left = LIMIT
                .checked_sub(start.elapsed())
                .ok_or("the CLI did not answer in time")?;
            let line = receive
                .recv_timeout(left)
                .map_err(|_| "the CLI stopped or did not answer in time".to_string())?;
            if let Ok(value) = serde_json::from_str::<Value>(&line)
                && wanted(&value)
            {
                drop(stdin);
                return Ok(value);
            }
        }
    })();
    let _ = child.kill();
    let _ = child.wait();
    result
}

/// A limit for one model reads as one name, such as "Fable weekly", not as two limits.
fn scoped(model: &str, label: &str) -> String {
    format!("{model} {}", label.to_lowercase())
}

/// "5-hour", "Weekly", or the length in hours or days.
fn window_label(minutes: u64) -> String {
    match minutes {
        300 => "5-hour".to_string(),
        10080 => "Weekly".to_string(),
        m if m >= 1440 && m % 1440 == 0 => format!("{}-day", m / 1440),
        m if m % 60 == 0 => format!("{}-hour", m / 60),
        m => format!("{m}-minute"),
    }
}

fn group_label(group: &str) -> String {
    match group {
        "session" | "five_hour" => "5-hour".to_string(),
        "weekly" => "Weekly".to_string(),
        "monthly" => "Monthly".to_string(),
        other => other.replace('_', " "),
    }
}

/// Claude's `get_usage` control request, in the stream-json mode that the Agent SDK uses.
/// It gives a list of limits, each with a group, a percent, and a reset time.
fn claude_windows(response: &Value) -> Value {
    let limits = &response["rate_limits"]["limits"];
    let windows: Vec<Value> = limits
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|l| {
            let percent = l["percent"].as_f64()?;
            let mut label = group_label(l["group"].as_str().unwrap_or(""));
            if let Some(model) = l["scope"]["model"]["display_name"].as_str() {
                label = scoped(model, &label);
            }
            Some(json!({
                "label": label,
                "percent": percent,
                "resetsAt": l["resets_at"],
                "active": l["is_active"].as_bool().unwrap_or(true),
            }))
        })
        .collect();
    json!({ "plan": response["subscription_type"], "windows": windows })
}

fn claude() -> Result<Value, String> {
    let bin = find_bin("claude").ok_or("no claude CLI on this computer")?;
    let request = |id: &str, subtype: &str| json!({ "type": "control_request", "request_id": id, "request": { "subtype": subtype } });
    let reply = ask(
        &bin,
        &[
            "-p",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--verbose",
        ],
        &[request("init", "initialize"), request("usage", "get_usage")],
        |v| v["type"] == "control_response" && v["response"]["request_id"] == "usage",
    )?;
    let response = &reply["response"];
    if response["subtype"] != "success" {
        return Err(response["error"]
            .as_str()
            .unwrap_or("Claude refused the usage request")
            .to_string());
    }
    if response["response"]["rate_limits_available"] == false {
        return Err("Claude gives no plan limits for this sign-in, such as an API key".to_string());
    }
    let mut result = claude_windows(&response["response"]);
    result["resets"] = crate::resets::claude_credits();
    Ok(result)
}

/// Codex's app-server gives a primary and a secondary window for each limit.
fn codex_windows(result: &Value) -> Value {
    let mut windows = Vec::new();
    let limits = result["rateLimitsByLimitId"]
        .as_object()
        .map(|m| m.values().cloned().collect())
        .unwrap_or_else(|| vec![result["rateLimits"].clone()]);
    for limit in &limits {
        let name = limit["limitName"].as_str();
        for slot in ["primary", "secondary"] {
            let w = &limit[slot];
            let (Some(percent), Some(minutes)) =
                (w["usedPercent"].as_f64(), w["windowDurationMins"].as_u64())
            else {
                continue;
            };
            let mut label = window_label(minutes);
            if let Some(name) = name {
                label = scoped(name, &label);
            }
            windows.push(json!({ "label": label, "percent": percent, "resetsAt": w["resetsAt"], "active": true }));
        }
    }
    json!({
        "plan": result["rateLimits"]["planType"],
        "windows": windows,
    })
}

fn codex() -> Result<Value, String> {
    let bin = find_bin("codex").ok_or("no codex CLI on this computer")?;
    let reply = ask(
        &bin,
        &["app-server"],
        &[
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize",
                    "params": { "clientInfo": { "name": "whystack-ui", "version": env!("CARGO_PKG_VERSION") } } }),
            json!({ "jsonrpc": "2.0", "method": "initialized" }),
            json!({ "jsonrpc": "2.0", "id": 2, "method": "account/rateLimits/read", "params": null }),
        ],
        |v| v["id"] == 2,
    )?;
    if let Some(error) = reply["error"]["message"].as_str() {
        return Err(error.to_string());
    }
    let mut result = codex_windows(&reply["result"]);
    result["source"] = json!("app-server");
    result["resets"] = crate::resets::codex_credits(&reply["result"]);
    Ok(result)
}

/// The folders in a folder, newest name first. Codex names its log folders by year, month, and day.
fn folders(dir: &Path) -> Vec<PathBuf> {
    let mut list: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    list.sort();
    list.reverse();
    list
}

/// The newest log in the two newest day folders, as a session can run past midnight.
fn newest_codex_log(root: &Path) -> Option<(PathBuf, SystemTime)> {
    let days: Vec<PathBuf> = folders(root)
        .iter()
        .flat_map(|year| folders(year))
        .flat_map(|month| folders(&month))
        .take(2)
        .collect();
    days.iter()
        .flat_map(|day| fs::read_dir(day).into_iter().flatten().flatten())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "jsonl"))
        .filter_map(|p| Some((fs::metadata(&p).ok()?.modified().ok()?, p)))
        .max()
        .map(|(time, path)| (path, time))
}

/// The limits in a Codex log record. None after a reset, as the log still holds the old percent.
fn codex_log_windows(limits: &Value, now: u64) -> Option<Value> {
    let mut windows = Vec::new();
    for slot in ["primary", "secondary"] {
        let w = &limits[slot];
        let (Some(percent), Some(minutes)) =
            (w["used_percent"].as_f64(), w["window_minutes"].as_u64())
        else {
            continue;
        };
        if w["resets_at"].as_u64().is_none_or(|at| at <= now) {
            return None;
        }
        windows.push(json!({ "label": window_label(minutes), "percent": percent, "resetsAt": w["resets_at"], "active": true }));
    }
    (!windows.is_empty())
        .then(|| json!({ "plan": limits["plan_type"], "windows": windows, "source": "log" }))
}

/// Codex writes its limits into the session log after each turn, so a new log needs no CLI start.
fn codex_from_log() -> Option<Value> {
    let (path, modified) = newest_codex_log(&home()?.join(".codex/sessions"))?;
    if modified.elapsed().ok()? > LOG_AGE {
        return None;
    }
    let mut file = File::open(&path).ok()?;
    let len = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(len.saturating_sub(LOG_TAIL)))
        .ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let record = text
        .lines()
        .rev()
        .filter(|l| l.contains("\"token_count\"") && l.contains("\"rate_limits\""))
        .find_map(|l| serde_json::from_str::<Value>(l).ok())?;
    codex_log_windows(&record["payload"]["rate_limits"], seconds_now())
}

/// Muse Code sends its session and weekly limits only as a `usage/changed` event in a running
/// session, so the page cannot ask for them without a prompt.
fn muse() -> Result<Value, String> {
    find_bin("muse").ok_or("no muse CLI on this computer")?;
    Err("Muse Code shows its session and weekly limits only while a session runs".to_string())
}

fn saved_file() -> Result<PathBuf, String> {
    Ok(state_dir()?.join("limits.json"))
}

fn saved() -> Map<String, Value> {
    saved_file()
        .ok()
        .and_then(|f| fs::read_to_string(f).ok())
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

/// The last saved read of one provider.
pub fn saved_entry(id: &str) -> Option<Value> {
    saved().get(id).cloned()
}

fn store(id: &str, entry: &Value) -> Result<(), String> {
    let _lock = SAVED.lock().unwrap_or_else(|p| p.into_inner());
    let mut all = saved();
    all.insert(id.to_string(), entry.clone());
    save(&saved_file()?, &Value::Object(all).to_string())
}

/// A fresh read of Codex asks the CLI, as only the CLI lists the resets.
fn read(id: &str, fresh: bool) -> Result<Value, String> {
    match id {
        "claude" => claude(),
        "codex" if fresh => codex(),
        "codex" => codex_from_log().map_or_else(codex, Ok),
        _ => muse(),
    }
}

/// With no id: the saved limits of each provider with a CLI on this computer, at once. With an id: that provider, read again
/// when its saved read is older than `MAX_AGE` or `fresh` is set. A failed read keeps the last good limits.
pub fn limits_json(id: Option<&str>, fresh: bool) -> Result<String, String> {
    let all = saved();
    let Some(id) = id else {
        // A provider with no CLI on this computer has no limits to show.
        let providers: Vec<Value> = LIST
            .iter()
            .filter(|(id, _)| find_bin(id).is_some() && crate::connected::usable(id))
            .map(|(id, name)| {
                all.get(*id)
                    .cloned()
                    .unwrap_or_else(|| json!({ "id": id, "name": name, "pending": true }))
            })
            .collect();
        return Ok(json!({ "providers": providers }).to_string());
    };
    let (id, name) = *LIST
        .iter()
        .find(|(known, _)| *known == id)
        .ok_or("no such provider")?;
    crate::connected::require(id)?;
    let last = all.get(id);
    let age = last
        .and_then(|l| l["readAt"].as_u64())
        .map(|at| seconds_now().saturating_sub(at));
    if let Some(last) = last
        && !fresh
        && age.is_some_and(|a| a < MAX_AGE)
    {
        return Ok(last.to_string());
    }
    let mut entry = match read(id, fresh) {
        Ok(value) => value,
        Err(e) => match last {
            Some(last) if last["windows"].as_array().is_some_and(|w| !w.is_empty()) => {
                let mut kept = last.clone();
                kept["stale"] = json!(e);
                return Ok(kept.to_string());
            }
            _ => json!({ "error": e }),
        },
    };
    // A Codex log has no resets, so the resets of the last CLI read stay.
    if entry["resets"].is_null()
        && let Some(last) = last
    {
        entry["resets"] = last["resets"].clone();
    }
    entry["id"] = json!(id);
    entry["name"] = json!(name);
    entry["readAt"] = json!(seconds_now());
    if let Err(e) = store(id, &entry) {
        entry["saveError"] = json!(e);
    }
    Ok(entry.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_claude_limits() {
        let response = json!({ "subscription_type": "max", "rate_limits": { "limits": [
            { "group": "weekly", "percent": 16, "resets_at": "2026-11-21T11:00:00Z", "scope": null, "is_active": true },
            { "group": "weekly", "percent": 0, "scope": { "model": { "display_name": "Fable" } }, "is_active": false }
        ]}});
        let out = claude_windows(&response);
        assert_eq!(out["plan"], "max");
        assert_eq!(out["windows"][0]["label"], "Weekly");
        assert_eq!(out["windows"][1]["label"], "Fable weekly");
    }

    #[test]
    fn reads_codex_limits() {
        let result = json!({ "rateLimits": { "planType": "pro" }, "rateLimitsByLimitId": { "codex": {
            "limitName": null,
            "primary": { "usedPercent": 7, "windowDurationMins": 300, "resetsAt": 1 },
            "secondary": { "usedPercent": 30, "windowDurationMins": 10080, "resetsAt": 2 } } },
            "rateLimitResetCredits": { "availableCount": 3 } });
        let out = codex_windows(&result);
        assert_eq!(out["windows"][0]["label"], "5-hour");
        assert_eq!(out["windows"][1]["label"], "Weekly");
    }

    #[test]
    fn reads_codex_log_limits() {
        let limits = json!({ "plan_type": "prolite",
            "primary": { "used_percent": 7.0, "window_minutes": 10080, "resets_at": 200 }, "secondary": null });
        let out = codex_log_windows(&limits, 100).expect("limits before the reset");
        assert_eq!(out["plan"], "prolite");
        assert_eq!(out["windows"][0]["label"], "Weekly");
        assert!(codex_log_windows(&limits, 300).is_none());
    }
}
