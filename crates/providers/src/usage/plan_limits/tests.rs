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

#[test]
fn drops_the_claude_resets_of_an_older_version() {
    let old = json!({ "claude": { "resets": { "count": 1 }, "plan": "max" }, "codex": { "resets": { "count": 2 } } });
    let kept = without_old_resets(old.as_object().unwrap().clone());
    assert_eq!(Value::Object(kept), json!({ "claude": { "plan": "max" }, "codex": { "resets": { "count": 2 } } }));
}

#[test]
fn reads_antigravity_limits() {
    let bucket = |name: &str, left: Value| json!({ "name": name, "remaining_fraction": left, "reset_time": "2026-12-28T11:00:00Z" });
    let gemini = json!({ "name": "Gemini", "buckets": [bucket("5-hour", json!(0.25)), bucket("Weekly", Value::Null)] });
    let claude = json!({ "name": "Claude", "buckets": [bucket("Weekly", json!(0))] });
    let out = antigravity_windows(&json!({ "usage": { "groups": [gemini, claude] } })).unwrap();
    let windows = out["windows"].as_array().unwrap();
    assert_eq!(windows.len(), 2);
    assert_eq!((&windows[0]["label"], &windows[0]["percent"]), (&json!("Gemini 5-hour"), &json!(75.0)));
    assert_eq!((&windows[1]["label"], &windows[1]["percent"]), (&json!("Claude weekly"), &json!(100.0)));
    assert_eq!(windows[0]["resetsAt"], "2026-12-28T11:00:00Z");
    assert!(antigravity_windows(&json!({ "error": "x" })).is_none());
}
