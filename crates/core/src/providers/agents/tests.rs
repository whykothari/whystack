use super::*;

#[test]
fn returns_when_a_killed_child_leaves_its_pipe_open() {
    let start = Instant::now();
    let mut command = Spec::new("/bin/sh");
    command.args(["-c", "sleep 20 & kill -9 $$"]);
    let (ok, _) = run_capped(&mut command, Duration::from_secs(1)).unwrap();
    assert!(!ok);
    assert!(start.elapsed() < Duration::from_secs(8));
}

#[test]
fn stops_the_whole_group_after_the_limit() {
    let start = Instant::now();
    let mut command = Spec::new("/bin/sh");
    command.args(["-c", "sleep 20 & wait"]);
    let reply = run_capped(&mut command, Duration::from_secs(1));
    assert!(reply.unwrap_err().contains("more than 1 seconds"));
    assert!(start.elapsed() < Duration::from_secs(8));
}

#[test]
fn reads_grok_models() {
    assert_eq!(
        crate::providers::adapters::grok::signed_in("You are logged in as a@example.com\n* grok-4 (default)"),
        Some(true)
    );
    assert_eq!(
        crate::providers::adapters::grok::signed_in("Not logged in. Run grok login."),
        Some(false)
    );
    assert_eq!(crate::providers::adapters::grok::signed_in("* grok-4"), None);
}

#[test]
fn says_what_to_do() {
    let codex = &AGENTS[1];
    let row = json!({ "path": "~/bin/codex", "version": "0.1", "auth": { "state": "signed_out" } });
    assert_eq!(
        status(codex, &row),
        (
            "error",
            Some("Codex is not signed in. Run codex login.".to_string())
        )
    );
    let broken = json!({ "path": "~/bin/codex", "version": null, "auth": null });
    assert_eq!(status(codex, &broken).0, "warning");
    assert_eq!(
        status(codex, &json!({ "path": null, "app": null })).0,
        "missing"
    );
}

#[test]
fn keeps_one_good_result() {
    let good = json!({ "id": "codex", "path": "~/bin/codex", "auth": { "state": "signed_in" } });
    let mut row = json!({ "id": "codex", "path": "~/bin/codex", "auth": { "state": "unknown" } });
    keep_last_good(&mut row, Some(&good));
    assert_eq!(row["auth"]["state"], "signed_in");
    assert_eq!(row["retained"], true);
    let mut next = json!({ "id": "codex", "path": "~/bin/codex", "auth": { "state": "unknown" } });
    keep_last_good(&mut next, Some(&row));
    assert_eq!(next["auth"]["state"], "unknown");
}
