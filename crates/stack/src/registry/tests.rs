use super::*;

#[test]
fn reads_only_safe_names() {
    let names = names_in("skills = [\"a\", \"../b\", \".c\", \"d-1\"]\n", "skills");
    assert_eq!(names, vec!["a", "d-1"]);
}

#[test]
fn maps_a_role_skill_to_the_registry() {
    let dir = std::env::temp_dir().join(format!("whystack-registry-{}", std::process::id()));
    fs::create_dir_all(dir.join(SKILLS)).unwrap();
    assert_eq!(real_path(&dir, "roles/r/r/skills/x/SKILL.md"), "skills-registry/x/SKILL.md");
    assert_eq!(real_path(&dir, "roles/r/r/r.toml"), "roles/r/r/r.toml");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn lists_the_own_mode_first() {
    let dir = std::env::temp_dir().join(format!("whystack-configs-{}", std::process::id()));
    for mode in ["r", "a", "z"] {
        fs::create_dir_all(dir.join(format!("roles/r/{mode}"))).unwrap();
        fs::write(dir.join(mode_path("r", mode)), format!("skills = [\"{mode}\"]\n")).unwrap();
    }
    fs::create_dir_all(dir.join("roles/r/empty")).unwrap();
    assert_eq!(listed(&dir, "r"), ["r", "a", "z"]);
    fs::remove_dir_all(&dir).unwrap();
}
