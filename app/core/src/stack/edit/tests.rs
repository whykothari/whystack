use super::*;

#[test]
fn reads_an_inherit_list_as_toml() {
    let text = "inherit = [\n  'core', # a # note\n  \"a#b\",\n]\n[x]\ninherit = [\"no\"]\n";
    let (items, span) = inherit_list(text).unwrap();
    assert_eq!(items, ["core", "a#b"]);
    let (open, end) = span.unwrap();
    assert_eq!(&text[open..end], "[\n  'core', # a # note\n  \"a#b\",\n]");
    assert!(inherit_list("inherit = [1]\n").is_err());
    assert_eq!(inherit_list("[x]\n").unwrap().0, Vec::<String>::new());
}

#[test]
fn removes_only_its_own_plugin_entry() {
    let text = "{\n  \"plugins\": [\n    {\"name\": \"a\"},\n    {\"name\": \"b\"},\n    {\"name\": \"c\"}\n  ]\n}\n";
    let parse = |t: &str| serde_json::from_str::<Value>(t).unwrap()["plugins"].clone();
    for (gone, left) in [("a", ["b", "c"]), ("b", ["a", "c"]), ("c", ["a", "b"])] {
        let out = without_plugin(text, gone).unwrap().unwrap();
        assert_eq!(
            parse(&out),
            json!(left.map(|n| json!({ "name": n }))),
            "{gone}"
        );
    }
    assert_eq!(without_plugin(text, "z").unwrap(), None);
    let one = "{\n  \"plugins\": [\n    {\"name\": \"a\"}\n  ]\n}\n";
    assert_eq!(
        parse(&without_plugin(one, "a").unwrap().unwrap()),
        json!([])
    );
}

#[test]
fn refuses_the_name_none_for_a_mode() {
    assert!(mode_name_free("none").is_err());
}

#[test]
fn checks_paths_and_names() {
    assert!(check_name("pen-design").is_ok());
    assert!(check_name("Pen").is_err());
    assert!(check_name("../x").is_err());
    for bad in [
        "../x/SKILL.md",
        "roles/../../x",
        "app/bin/whystack",
        "roles",
        "roles//x",
        "/roles/x",
    ] {
        assert!(stack_path(bad).is_err(), "{bad}");
    }
}

#[test]
fn puts_top_level_keys_before_the_first_table() {
    assert_eq!(first_table("[claude]\nx = 1\n"), 0);
    assert_eq!(first_table("# a\nmcp = []\n  [codex]\n"), 13);
    assert_eq!(first_table("a = 1\n"), 6);
}

#[test]
fn sets_off_and_keeps_comments() {
    let text = "[skills]\n# keep me\noff = [\n  \"a\", # why\n  \"b\",\n]\n\n[claude]\nx = 1\n";
    let out = set_off(text, "skills", &["a".into(), "c".into()]).unwrap();
    assert_eq!(
        out,
        "[skills]\n# keep me\noff = [\n  \"a\",\n  \"c\",\n]\n\n[claude]\nx = 1\n"
    );
    let out = set_off(
        "[claude.skills]\noff = []\n",
        "claude.skills",
        &["z".into()],
    )
    .unwrap();
    assert_eq!(out, "[claude.skills]\noff = [\"z\"]\n");
    let out = set_off("[ui]\n", "codex.skills", &[]).unwrap();
    assert_eq!(out, "[ui]\n\n[codex.skills]\noff = []\n");
    let text = "[codex.skills]\noff = [\"g\"]\n";
    let on = set_off(text, "codex.skills", &["g".into(), "h".into()]).unwrap();
    assert_eq!(on, "[codex.skills]\noff = [\"g\", \"h\"]\n");
    assert_eq!(set_off(&on, "codex.skills", &["g".into()]).unwrap(), text);
}

#[test]
fn finds_the_hook_block() {
    let text = "[claude]\na = 1\n\n[[claude.hooks.PreToolUse]]\nm = \"x\"\n\n[[claude.hooks.PreToolUse.hooks]]\nc = \"y\"\n\n[codex]\n";
    let (s, e) = block(text, "claude.hooks").unwrap().unwrap();
    assert!(text[s..e].starts_with("[[claude.hooks.PreToolUse]]"));
    assert!(text[e..].starts_with("[codex]"));
    assert!(block(text, "codex.hooks").unwrap().is_none());
}
