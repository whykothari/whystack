use super::*;

#[test]
fn copies_the_listed_skills_and_finds_old_copies() {
    let dir = std::env::temp_dir().join(format!("whystack-refresh-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("skills-registry/a/refs")).unwrap();
    fs::write(dir.join("skills-registry/a/SKILL.md"), "A").unwrap();
    fs::write(dir.join("skills-registry/a/refs/x.md"), "X").unwrap();
    fs::write(dir.join("skills-registry/a/run.sh"), "echo").unwrap();
    fs::set_permissions(dir.join("skills-registry/a/run.sh"), std::os::unix::fs::PermissionsExt::from_mode(0o755))
        .unwrap();
    fs::create_dir_all(dir.join("roles/r/r/skills/old")).unwrap();
    fs::write(dir.join("roles/r/r/r.toml"), "skills = [\"a\"]\n").unwrap();
    let stack = Stack::load(&dir).unwrap();
    assert!(mode_stale(&stack, "r"));
    assert_eq!(stale_modes(&stack), ["r"]);
    copy_mode_skills(&stack, "r").unwrap();
    assert_eq!(fs::read_to_string(dir.join("roles/r/r/skills/a/refs/x.md")).unwrap(), "X");
    assert!(!dir.join("roles/r/r/skills/old").exists());
    let mode = std::os::unix::fs::PermissionsExt::mode(
        &fs::metadata(dir.join("roles/r/r/skills/a/run.sh")).unwrap().permissions(),
    );
    assert_eq!(mode & 0o111, 0o111);
    assert!(!mode_stale(&stack, "r"));
    fs::write(dir.join("skills-registry/a/SKILL.md"), "B").unwrap();
    assert!(mode_stale(&stack, "r"));
    fs::write(dir.join("roles/r/r/r.toml"), "skills = [\"gone\"]\n").unwrap();
    assert!(copy_mode_skills(&stack, "r").is_err());
    assert!(refresh(&stack, &["core".to_string()]).is_err());
    let _ = fs::remove_dir_all(&dir);
}
