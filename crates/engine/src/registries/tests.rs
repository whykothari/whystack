use super::git_copy::{Record, is_old};
use super::read_entries::{Kind, entries, shape};
use std::fs;
use std::path::PathBuf;

const SERVER: &str = r#"{"mcpServers":{"s":{"type":"stdio","command":"npx"}}}"#;

fn repo(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("whystack-registry-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    for (path, text) in files {
        fs::create_dir_all(dir.join(path).parent().unwrap()).unwrap();
        fs::write(dir.join(path), text).unwrap();
    }
    fs::canonicalize(dir).unwrap()
}

#[test]
fn reads_a_stack() {
    let market = r#"{"name":"whystack","plugins":[{"name":"r","source":"./roles/r/r"},{"name":"t","source":"./plugin-registry/t"}]}"#;
    let dir = repo(
        "stack",
        &[
            (".claude-plugin/marketplace.json", market),
            ("plugin-registry/t/plugin.json", r#"{"name":"t","version":"1.0.0","description":"T"}"#),
            ("plugin-registry/t/mcp.json", SERVER),
            ("skill-registry/a/SKILL.md", "---\nname: a\ndescription: A skill\n---\n"),
        ],
    );
    let found: Vec<String> = entries(&dir)
        .into_iter()
        .map(|e| format!("{} {} {}", e.kind.text(), e.name, e.from.unwrap_or_default()).trim_end().to_string())
        .collect();
    assert_eq!(found, ["plugin t", "mcp s t", "skill a"], "a role plugin is no entry");
    assert!(!shape(&dir).unwrap().marketplace);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn reads_a_marketplace_and_a_skill_repo() {
    let market = r#"{"name":"m","plugins":[{"name":"p","source":"../../x"}]}"#;
    let dir = repo("market", &[(".claude-plugin/marketplace.json", market)]);
    assert!(shape(&dir).unwrap().marketplace);
    assert_eq!(entries(&dir)[0].folder, None, "a source outside the repo has no folder");
    fs::remove_dir_all(dir).unwrap();
    let dir = repo("skills", &[("skills/b/SKILL.md", "---\nname: b\ndescription: \"Say \\\"b\\\"\"\n---\n")]);
    assert_eq!(entries(&dir)[0].description, "Say \"b\"");
    assert_eq!((entries(&dir)[0].kind, entries(&dir)[0].name.as_str()), (Kind::Skill, "b"));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn reads_nothing_through_a_link() {
    let dir = repo("link", &[("out/b/SKILL.md", "---\nname: b\ndescription: B\n---\n"), ("in/README.md", "x")]);
    std::os::unix::fs::symlink(dir.join("out"), dir.join("in/skills")).unwrap();
    assert!(entries(&dir.join("in")).is_empty());
    assert!(shape(&dir.join("in")).is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn refreshes_after_a_day_and_waits_after_a_failure() {
    let day = 24 * 60 * 60;
    let record = |at, tried| Record { at, tried, ..Record::default() };
    assert!(is_old(&record(None, None), day));
    assert!(!is_old(&record(Some(day), Some(day)), day + 60));
    assert!(is_old(&record(Some(0), Some(0)), day + 60));
    assert!(!is_old(&record(Some(0), Some(day)), day + 60));
}

#[test]
fn keeps_the_first_registry_of_a_name() {
    use serde_json::json;
    let names = ["claude-plugins-official".to_string(), "openai-curated".to_string()];
    let mut lists = vec![
        vec![json!({ "kind": "plugin", "name": "figma" })],
        vec![
            json!({ "kind": "plugin", "name": "figma" }),
            json!({ "kind": "mcp", "name": "figma", "from": "figma" }),
            json!({ "kind": "plugin", "name": "spreadsheets" }),
        ],
    ];
    super::dedupe(&mut lists, &names);
    assert_eq!(lists[0][0]["alsoIn"], json!(["openai-curated"]));
    let left: Vec<&str> = lists[1].iter().map(|e| e["name"].as_str().unwrap()).collect();
    assert_eq!(left, ["spreadsheets"], "the copy and its server go, the other plugin stays");
}
