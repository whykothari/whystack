use super::numbers::*;
use super::*;
use std::path::PathBuf;

fn put(root: &Path, path: &str, text: &str) {
    let full = root.join(path);
    fs::create_dir_all(full.parent().unwrap()).unwrap();
    fs::write(full, text).unwrap();
}

fn stack(name: &str) -> (PathBuf, Stack) {
    let root = std::env::temp_dir().join(format!("whystack-versions-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    put(&root, "skills/note/SKILL.md", "---\nname: note\ndescription: d\n---\n\nHi\n");
    put(&root, "skills/other/SKILL.md", "---\nname: other\ndescription: d\nmetadata:\n  version: \"1.2.3\"\n---\n");
    put(&root, "plugins/tool/plugin.json", "{\"name\":\"tool\",\"version\":\"0.1.0\"}");
    put(&root, "plugins/tool/mcp.json", "{\"mcpServers\":{\"a\":{\"url\":\"https://a\"}}}");
    put(&root, "roles/r/r/r.toml", "inherit = [\"tool\"]\nskills = [\"note\"]\n");
    put(&root, "roles/r/r/plugin.json", "{\n  \"name\": \"r\",\n  \"version\": \"0.1.0\"\n}\n");
    put(&root, "roles/r/sub/sub.toml", "inherit = [\"r\"]\nskills = []\n");
    put(&root, "roles/r/sub/plugin.json", "{\"name\":\"sub\",\"version\":\"2.0.0\"}");
    let stack = Stack::load(&root).unwrap();
    (root, stack)
}

fn base(stack: &Stack) -> Baseline {
    compare(stack, Baseline::new()).settled()
}

fn steps(stack: &Stack, old: &Baseline) -> Vec<String> {
    compare(stack, old.clone()).changes.iter().map(|c| format!("{} {} {}", c.name, c.level.name(), c.to)).collect()
}

#[test]
fn picks_the_next_number() {
    assert_eq!(bump("0.1.0", Level::Patch), "0.1.1");
    assert_eq!(bump("0.1.4", Level::Minor), "0.2.0");
    assert_eq!(bump("0.9.4", Level::Major), "1.0.0");
    assert_eq!(bump("v1.2.3-beta.1", Level::Patch), "1.2.4");
    assert_eq!(bump("1.0", Level::Minor), "1.1.0");
    assert_eq!(bump("latest", Level::Patch), "0.1.1");
}

#[test]
fn keeps_the_skill_text_and_its_hash_when_the_version_changes() {
    for (text, first) in [
        ("---\nname: a\n---\nbody\n", "0.1.0"),
        ("---\nname: a\nmetadata:\n  author: me\n  version: '1.0' # x\nlicense: MIT\n---\nbody\n", "1.0"),
        ("---\nname: a\nmetadata:\n  author: me\n---\n", "0.1.0"),
        ("---\nname: a\nmetadata: {author: me, version: \"3.0.0\"}\n---\n", "3.0.0"),
        ("---\nname: a\nversion: 4.0.0\n---\n", "4.0.0"),
        ("---\r\nname: a\r\n---\r\nbody\r\n", "0.1.0"),
    ] {
        assert_eq!(skill_version(text).as_deref(), Some(first), "{text}");
        let new = skill_with_version(text, "9.8.7").unwrap();
        assert_eq!(skill_version(&new).as_deref(), Some("9.8.7"), "{new}");
        assert_eq!(skill_without_version(&new), skill_without_version(text), "{new}");
        assert_eq!(new.contains("author"), text.contains("author"));
    }
    assert_eq!(skill_version("no frontmatter"), None);
}

#[test]
fn changes_only_the_version_in_a_manifest() {
    let text = "{\n    \"deps\": {\"version\": \"0.1.0\"},\n    \"version\" : \"0.1.0\"\n}";
    let new = manifest_with_version(text, "0.2.0").unwrap();
    assert_eq!(new, text.replace("\"version\" : \"0.1.0\"", "\"version\" : \"0.2.0\""));
    assert_eq!(manifest_without_version(&new), manifest_without_version(text));
    assert_eq!(manifest_version(&manifest_with_version("{\"name\":\"a\"}", "0.1.1").unwrap()).unwrap(), "0.1.1");
    assert_eq!(manifest_version("[]"), None);
}

#[test]
fn records_first_and_then_finds_a_direct_edit() {
    let (root, stack) = stack("edit");
    assert!(steps(&stack, &Baseline::new()).is_empty());
    let old = base(&stack);
    assert!(steps(&stack, &old).is_empty());
    assert_eq!(from_json(&to_json(&old)), old);
    put(&root, "skills/note/SKILL.md", "---\nname: note\ndescription: d\n---\n\nHello\n");
    assert_eq!(steps(&stack, &old), ["note patch 0.1.1", "r patch 0.1.1", "sub patch 2.0.1"]);
    put(&root, "roles/r/r/skills/note/SKILL.md", "copy");
    assert_eq!(steps(&stack, &old).len(), 3);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn an_added_part_is_minor_and_a_removed_part_is_major() {
    let (root, stack) = stack("levels");
    let old = base(&stack);
    put(&root, "roles/r/r/r.toml", "inherit = [\"tool\"]\nskills = [\"note\", \"other\"]\n");
    assert_eq!(steps(&stack, &old), ["r minor 0.2.0", "sub minor 2.1.0"]);
    put(&root, "plugins/tool/mcp.json", "{\"mcpServers\":{\"b\":{\"url\":\"https://a\"}}}");
    assert_eq!(steps(&stack, &old), ["tool major 1.0.0", "r major 1.0.0", "sub major 3.0.0"]);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn accepts_a_version_from_another_computer() {
    let (root, stack) = stack("pulled");
    let old = base(&stack);
    put(&root, "plugins/tool/plugin.json", "{\"name\":\"tool\",\"version\":\"0.2.0\",\"x\":1}");
    let compared = compare(&stack, old);
    assert!(compared.changes.is_empty());
    let new = compared.recorded();
    assert_eq!(new["plugins/tool"].version, "0.2.0");
    assert!(steps(&stack, &new).is_empty());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn an_edited_registry_item_becomes_yours_and_an_update_does_not() {
    let (root, stack) = stack("external");
    let row = |commit: &str| lock::Row {
        shop: "shop".into(),
        entry: "other".into(),
        commit: commit.into(),
        tree: String::new(),
    };
    lock::write(&root, &lock::Rows::from([("skills/other".to_string(), row("c1"))])).unwrap();
    let old = base(&stack);
    put(&root, "skills/other/new.md", "x");
    lock::write(&root, &lock::Rows::from([("skills/other".to_string(), row("c2"))])).unwrap();
    assert!(steps(&stack, &old).is_empty());
    lock::write(&root, &lock::Rows::from([("skills/other".to_string(), row("c1"))])).unwrap();
    let compared = compare(&stack, old.clone());
    let change = &compared.changes[0];
    assert!(change.became_yours);
    assert_eq!((change.to.as_str(), compared.yours[0].shop.as_str()), ("1.3.0", "shop"));
    assert!(compared.rows_left(&stack).unwrap().unwrap().is_empty());
    assert_eq!(compared.settled()["skills/other"].commit, "");
    assert_eq!(compared.recorded(), old);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn finds_all_parts_of_a_mode() {
    let (root, stack) = stack("parts");
    let keys: Vec<String> = mode_items(&stack, "sub").into_iter().collect();
    assert_eq!(keys, ["plugins/tool", "roles/r/r", "roles/r/sub", "skills/note"]);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_registry_role_keeps_its_number_when_only_its_skill_changed() {
    let (root, stack) = stack("role");
    let row = lock::Row { shop: "shop".into(), entry: "r".into(), commit: "c1".into(), tree: String::new() };
    lock::write(&root, &lock::Rows::from([("roles/r".to_string(), row)])).unwrap();
    let old = base(&stack);
    put(&root, "skills/note/new.md", "x");
    assert_eq!(steps(&stack, &old), ["note minor 0.2.0"]);
    assert!(compare(&stack, old.clone()).yours.is_empty());
    put(&root, "roles/r/r/notes.md", "x");
    let compared = compare(&stack, old);
    assert_eq!(compared.yours[0].row, "roles/r");
    assert!(compared.changes.iter().all(|c| c.became_yours == (c.kind == "role")));
    assert_eq!(compared.settled()["roles/r/sub"].commit, "");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_record_keeps_the_old_files_of_an_item_with_no_number() {
    let (root, stack) = stack("unnumbered");
    put(&root, "plugins/bare/data", "a");
    let old = base(&stack);
    put(&root, "plugins/bare/data", "b");
    let compared = compare(&stack, old.clone());
    assert!(compared.changes.is_empty());
    assert_eq!(compared.recorded(), old);
    assert_ne!(compared.settled(), old);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn reads_only_a_direct_child_and_edits_a_top_level_version_in_place() {
    let nested = "---\nname: a\nmetadata:\n  tool:\n    version: \"7.0.0\"\n---\n";
    assert_eq!(skill_version(nested).as_deref(), Some("0.1.0"));
    let new = skill_with_version(nested, "0.1.1").unwrap();
    assert!(new.contains("metadata:\n  version: \"0.1.1\"\n  tool:\n    version: \"7.0.0\"\n"), "{new}");
    let top = "---\nname: a\nversion: 4.0.0\nmetadata:\n  author: me\n---\n";
    let new = skill_with_version(top, "4.0.1").unwrap();
    assert_eq!(new, top.replace("4.0.0", "\"4.0.1\""));
}
