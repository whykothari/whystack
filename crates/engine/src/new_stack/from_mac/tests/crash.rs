use super::*;

#[test]
fn a_crash_with_no_readable_copy_keeps_the_stack() {
    let home = made_up("lost");
    let key = ".whystack/state/vault.key";
    put(&home, key, &"0a".repeat(32));
    skill(&home, ".codex/skills", "bar", "three");
    let hook = json!([{ "hooks": [{ "type": "command", "command": "echo both" }] }]);
    let settings = json!({ "env": { "SOME_TOKEN": TOKEN.concat() }, "hooks": { "Stop": hook } });
    put(&home, ".claude/settings.json", &settings.to_string());
    put(&home, "tmp/stop", "kill -9 $PPID; exit 1");
    assert!(!inner(&home, "again").0);
    let stack = home.join(".whystack/stack");
    for (path, target) in state_of(&home) {
        if path.is_symlink() && Path::new(&target).starts_with(&stack) {
            fs::remove_file(path).unwrap();
        }
    }
    assert!(!leftover::linked(&home, &stack));
    fs::remove_file(home.join("tmp/stop")).unwrap();
    put(&home, key, &"0b".repeat(32));
    for _ in 0..2 {
        let (ok, text) = inner(&home, "again");
        assert!(!ok && text.contains("a setup stopped half way"), "{text}");
    }
    assert!(!home.join(".codex/skills/bar").exists());
    assert!(home.join(".whystack/stack/skills/bar/SKILL.md").is_file());
    fs::remove_dir_all(home).unwrap();
}
