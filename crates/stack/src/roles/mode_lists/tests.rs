use super::*;

#[test]
fn takes_each_mode_once() {
    let value =
        json!({ "mode": "a", "names": [1], "also": [{ "mode": "b", "names": [2] }, { "mode": "a", "names": [3] }] });
    let list = targets(&value, "r", "names").unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!((list[1].0.as_str(), list[1].1), ("b", &json!([2])));
    assert!(targets(&json!({ "also": [{ "mode": "../x" }] }), "r", "names").is_err());
    assert_eq!(targets(&json!({}), "r", "names").unwrap()[0].0, "r");
}

#[test]
fn writes_a_list_in_place_or_before_the_first_table() {
    let text = "inherit = []\nskills = [\"a\"]\n[x]\ny = 1\n";
    let out = with_list(text, "skills", &["a".into(), "b".into()]).unwrap();
    assert!(out.contains("skills = [\"a\", \"b\"]\n[x]"), "{out}");
    let out = with_list(text, "mcp", &["s".into()]).unwrap();
    assert!(out.contains("mcp = [\"s\"]\n[x]"), "{out}");
}

#[test]
fn takes_only_names_that_the_registries_hold() {
    let dir = std::env::temp_dir().join(format!("whystack-rolelist-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("skills-registry/tdd")).unwrap();
    fs::create_dir_all(dir.join("mcp-registry")).unwrap();
    fs::write(dir.join("skills-registry/tdd/SKILL.md"), "x").unwrap();
    fs::write(dir.join("mcp-registry/notion.json"), "{}").unwrap();
    assert_eq!(listed_names(&dir, "skills", &json!(["tdd", "tdd"])).unwrap(), ["tdd"]);
    assert_eq!(listed_names(&dir, "mcp", &json!(["notion"])).unwrap(), ["notion"]);
    assert!(listed_names(&dir, "skills", &json!([])).unwrap().is_empty());
    assert!(listed_names(&dir, "skills", &json!(["pr"])).is_err());
    assert!(listed_names(&dir, "skills", &json!(["../tdd"])).is_err());
    assert!(listed_names(&dir, "inherit", &json!(["tdd"])).is_err());
    assert!(listed_names(&dir, "mcp", &json!("notion")).is_err());
    assert_eq!(listed_names(&dir, "plugins", &json!(["a@b", "a@b"])).unwrap(), ["a@b"]);
    assert!(listed_names(&dir, "plugins", &json!(["a"])).is_err());
    let _ = fs::remove_dir_all(&dir);
}
