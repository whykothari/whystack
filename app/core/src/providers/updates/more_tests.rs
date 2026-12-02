use super::*;

#[test]
fn install_lines_need_no_shell() {
    assert_eq!(
        install_parts("npm install -g @openai/codex"),
        Ok(InstallParts::Npm("@openai/codex".into()))
    );
    assert_eq!(
        install_parts("curl -fsSL https://claude.ai/install.sh | bash"),
        Ok(InstallParts::Script("https://claude.ai/install.sh".into()))
    );
    assert_eq!(
        install_parts("curl https://cursor.com/install -fsS | bash"),
        Ok(InstallParts::Script("https://cursor.com/install".into()))
    );
    assert!(install_parts("rm -rf / ; echo").is_err());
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
