use super::*;

#[test]
fn an_update_keeps_your_edit_and_makes_the_item_yours() {
    if isolated("edited::an_update_keeps_your_edit_and_makes_the_item_yours") {
        return;
    }
    let skill = |text: &str| format!("---\nname: a\ndescription: d\n---\n{text}\n");
    shop(json!([]), &[("skills/a/SKILL.md", &skill("maker"))]);
    crate::registries::copy_entry::install(BUILT_IN, "skill", "a", false, None).unwrap();
    fs::write("stack/skills/a/SKILL.md", skill("mine")).unwrap();
    revision("shop", &[("skills/a/SKILL.md", &skill("maker again"))]);
    let body = r#"{"kind":"skills","name":"a"}"#;
    let answer: Value = serde_json::from_str(&item_update_json(body).unwrap()).unwrap();
    assert_eq!(answer["changed"], false);
    assert!(answer["said"].as_str().unwrap().contains("you edited a, so it is now yours"), "{answer}");
    let text = fs::read_to_string("stack/skills/a/SKILL.md").unwrap();
    assert!(text.contains("mine") && text.contains("0.1.1"), "{text}");
    assert!(rows().is_empty());
    assert!(item_update_json(body).unwrap_err().contains("yours"));
}
