use super::*;

#[test]
fn an_agent_with_no_install_gets_no_command() {
    assert!(install_spec(Install::None).is_err());
    assert!(install_command("antigravity").is_none());
    assert_eq!(install_command("codex"), Some(("Codex", Install::Npm("@openai/codex"))));
}

#[test]
fn a_restart_reads_the_process_group() {
    let gone = revive(
        "a".into(),
        "A".into(),
        "brew".into(),
        "running",
        String::new(),
        1,
        Some((999_999, None)),
    );
    assert_eq!((gone.state, gone.confirm), ("failed", false));
    assert_eq!(gone.output, CUT_SHORT);
    let old = revive(
        "b".into(),
        "B".into(),
        "brew".into(),
        "running",
        String::new(),
        1,
        None,
    );
    assert!(old.confirm);
    let unsure = revive(
        "c".into(),
        "C".into(),
        "brew".into(),
        "unconfirmed",
        CUT_SHORT.into(),
        1,
        None,
    );
    assert!(unsure.confirm);
    let queued = revive(
        "d".into(),
        "D".into(),
        "brew".into(),
        "queued",
        String::new(),
        0,
        None,
    );
    assert_eq!(queued.output, NOT_STARTED);
}

#[test]
fn picks_a_cask_only_when_it_names_the_app_bundle() {
    let cask = |token: &str, installed: bool, artifacts: &str| CaskApp { token: token.into(), installed, artifacts: artifacts.into() };
    let claude = r#"[{"uninstall":[{"quit":["com.anthropic.claudefordesktop"]}]},{"app":["Claude.app"]}]"#;
    let other = r#"[{"app":["Claude.app"]},{"zap":[{"trash":["~/Library/Caches/com.anthropic.claudefordesktopx"]}]}]"#;
    let id = Some("com.anthropic.claudefordesktop");
    assert_eq!(cask_source(&[cask("other", false, other), cask("claude", false, claude)], id), Source::SiteCask("claude".into()));
    assert_eq!(cask_source(&[cask("other", false, other)], id), Source::SelfApp);
    assert_eq!(cask_source(&[cask("claude", false, claude)], None), Source::SelfApp);
    assert_eq!(cask_source(&[cask("other", true, other)], id), Source::Cask("other".into()));
    assert!(names_bundle("~/Library/Caches/com.todesktop.230313mzl4w4u92.ShipIt", "com.todesktop.230313mzl4w4u92"));
    assert!(!names_bundle("x.com.todesktop.230313mzl4w4u92", "com.todesktop.230313mzl4w4u92"));
    assert!(!names_bundle(r#"{"quit":["com.vendor.editor.beta"]}"#, "com.vendor.editor"));
    assert!(names_bundle(r#"{"quit":["com.vendor.editor"]}"#, "com.vendor.editor"));
    assert!(!names_bundle(r#"{"quit":["com.vendor.editor.ShipIt.beta"]}"#, "com.vendor.editor"));
    assert!(!names_bundle(r#"{"quit":["com.vendor.editor.ShipIt.plist.beta"]}"#, "com.vendor.editor"));
    assert!(names_bundle("~/Library/Preferences/ByHost/com.vendor.editor.ShipIt.*.plist", "com.vendor.editor"));
}

#[test]
fn runs_a_self_update_only_for_a_marked_binary() {
    let dir = std::env::temp_dir().join(format!("whystack-marker-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let real = dir.join("agy");
    let mut bytes = vec![0u8; (1 << 20) - 5];
    bytes.extend_from_slice(b"https://antigravity.google/docs");
    std::fs::write(&real, &bytes).unwrap();
    assert!(has_marker(&real, "antigravity.google"));
    std::fs::write(&real, b"#!/bin/sh\necho grok\n").unwrap();
    assert!(!has_marker(&real, "x.ai"));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn trusts_a_saved_group_only_with_its_own_leader() {
    assert_eq!(elapsed_secs("05:07"), Some(307));
    assert_eq!(elapsed_secs("  02:00:01\n"), Some(7201));
    assert_eq!(elapsed_secs("1-00:00:10"), Some(86_410));
    assert_eq!(elapsed_secs("x"), None);
    assert!(same_start(Some(1_000), Some(1_002_000)));
    assert!(!same_start(Some(1_000), Some(1_600_000)), "a new process with the old group id is not the job");
    assert!(same_start(None, Some(1_600_000)), "a group with no leader keeps its id while it lives");
    assert!(same_start(Some(1_000), None), "a job saved before the spawn time was kept trusts the group");
}

#[test]
fn reads_the_version_of_the_cask_that_site_cask_names() {
    let info = serde_json::json!({ "casks": [
        { "token": "first", "version": "1.0", "artifacts": [{ "app": ["Editor.app"] }] },
        { "token": "second", "version": "2.0,9", "artifacts": [{ "app": ["Editor.app"] }] },
    ] });
    let item = Item { id: "x-app".into(), name: "Editor".into(), kind: "app", path: "/Applications/Editor.app".into(), source: Source::SiteCask("second".into()), with_cli: false };
    assert_eq!(cask_latest(&info, &item).as_deref(), Some("2.0"));
}
