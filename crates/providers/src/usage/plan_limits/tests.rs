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
