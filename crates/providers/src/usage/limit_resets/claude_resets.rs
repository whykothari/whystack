use super::*;

pub const API: &str = "https://api.anthropic.com";
pub const PROGRAM: &str = "cedar_ember";

pub const KINDS: [(&str, &str, &str); 4] = [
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

pub fn claude_kind(grant: &Value) -> &'static str {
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

pub fn valid_grant(id: &str) -> bool {
    (1..=40).contains(&id.len())
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "_-".contains(c))
}

pub fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

pub fn iso_seconds(text: &str) -> Option<i64> {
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

pub fn now_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

pub fn claude_resets(block: &Value, now: i64) -> Value {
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

pub fn claude_token() -> Result<String, String> {
    let text = if cfg!(target_os = "macos") && !whystack_base::macos_keychain::is_off() {
        let mut c = Spec::new("/usr/bin/security");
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

pub fn claude_organization() -> Result<String, String> {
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

pub fn claude_api(
    token: &str,
    path: &str,
    body: Option<&Value>,
    seconds: u64,
) -> Option<(u16, Value)> {
    let bin = find_bin("claude")?;
    let cli = version(&bin)
        .and_then(|v| v.split_whitespace().next().map(str::to_string))
        .unwrap_or_else(|| "0".to_string());
    let authorization = format!("Bearer {token}");
    let agent = format!("claude-cli/{cli} (external, cli)");
    let headers = [
        ("Authorization", authorization.as_str()),
        ("anthropic-beta", "oauth-2025-04-20"),
        ("user-agent", agent.as_str()),
        ("Content-Type", "application/json"),
    ];
    let body = body.map(Value::to_string);
    let (status, text) = whystack_base::web_request::call(
        &format!("{API}{path}"),
        &headers,
        body.as_deref(),
        1_048_576,
        Duration::from_secs(seconds),
    )?;
    Some((status, serde_json::from_str(&text).unwrap_or(Value::Null)))
}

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
        Some((status, _)) => {
            json!({ "error": format!("Claude could not read the resets (HTTP {status}).") })
        }
        None => json!({ "error": "Claude could not read the resets." }),
    }
}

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

pub fn uuid() -> Result<String, String> {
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

pub struct Failure {
    pub message: String,
    pub settled: bool,
}

pub fn settled(message: &str) -> Failure {
    Failure {
        message: message.to_string(),
        settled: true,
    }
}

pub fn unsettled(message: &str) -> Failure {
    Failure {
        message: message.to_string(),
        settled: false,
    }
}

pub static PENDING: Mutex<Option<HashMap<&'static str, String>>> = Mutex::new(None);

pub fn claude_reset(grant: &str, request: &str) -> Result<&'static str, Failure> {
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
