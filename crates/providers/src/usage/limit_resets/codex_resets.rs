use super::*;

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
    Ok(format!("{}-{}-{}-{}-{}", &hex[0..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..32]))
}

pub static PENDING: Mutex<Option<String>> = Mutex::new(None);

pub fn codex_reset(request: &str) -> Result<&'static str, String> {
    let failed = || "Codex could not redeem the reset credit.".to_string();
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

pub fn confirm(id: &str) -> Option<Value> {
    for wait in [0, 1, 2, 4] {
        thread::sleep(Duration::from_secs(wait));
        let entry: Value = limits_json(Some(id), true).ok().and_then(|t| serde_json::from_str(&t).ok())?;
        if entry["stale"].is_null() && entry["error"].is_null() {
            return Some(entry);
        }
    }
    None
}

pub fn reset_json(body: &str) -> Result<String, String> {
    let request: Value = serde_json::from_str(body).map_err(|_| "bad request")?;
    let id = request["id"].as_str().ok_or("no provider")?;
    crate::agents::connected_agents::require(id)?;
    if id != "codex" {
        return Err("no such provider".to_string());
    }
    let mut pending = PENDING.lock().unwrap_or_else(|p| p.into_inner());
    let key = match pending.as_ref() {
        Some(key) => key.clone(),
        None => uuid()?,
    };
    *pending = Some(key.clone());
    let outcome = codex_reset(&key)?;
    *pending = None;
    drop(pending);
    if outcome != "reset" {
        return Ok(json!({ "outcome": outcome }).to_string());
    }
    match confirm(id) {
        Some(limits) => Ok(json!({ "outcome": outcome, "limits": limits }).to_string()),
        None => Err("The reset was applied, but Codex could not confirm the new limits. Refresh to check.".to_string()),
    }
}
