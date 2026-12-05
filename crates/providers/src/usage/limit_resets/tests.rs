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
