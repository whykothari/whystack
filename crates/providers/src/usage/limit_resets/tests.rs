use super::*;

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
