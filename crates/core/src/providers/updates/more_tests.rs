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
        Some(999_999),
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
