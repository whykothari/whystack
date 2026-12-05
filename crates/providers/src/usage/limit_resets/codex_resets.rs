use super::*;

pub fn codex_reset(request: &str) -> Result<&'static str, Failure> {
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

pub fn confirm(id: &str) -> Option<Value> {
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

pub fn reset_json(body: &str) -> Result<String, String> {
    let request: Value = serde_json::from_str(body).map_err(|_| "bad request")?;
    let id = request["id"].as_str().ok_or("no provider")?;
    crate::agents::connected_agents::require(id)?;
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
