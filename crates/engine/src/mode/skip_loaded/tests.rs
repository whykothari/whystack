use super::*;
use crate::mode::tests::{env, scratch};

fn skill(folder: &Path, name: &str, text: &str) {
    fs::create_dir_all(folder.join(name)).unwrap();
    fs::write(folder.join(name).join("SKILL.md"), text).unwrap();
}

fn write(file: &Path, text: &str) {
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

fn stack(root: &Path) -> Stack {
    let plugins = root.join("stack/plugins");
    for (name, skills) in [("big", vec!["a", "b", "c"]), ("small", vec!["a", "b"]), ("tool", vec!["d"])] {
        for id in skills {
            skill(&plugins.join(name).join("skills"), id, id);
        }
    }
    write(&plugins.join("tool/mcp.json"), "{}");
    let list = ["big", "small", "tool"].map(|n| json!({"name": n, "source": format!("./plugins/{n}")}));
    write(&root.join("stack/.claude-plugin/marketplace.json"), &json!({"name":"s","plugins":list}).to_string());
    Stack::load(&root.join("stack")).unwrap()
}

fn picked(root: &Path, plugins: &[&str]) -> (Value, String) {
    let stack = stack(root);
    let mut ctx = Ctx::new(env(root), "mode", false).unwrap();
    let pick = json!({"plugins": plugins, "offPlugins": []});
    let claude = agent_values(&mut ctx, &stack, &root.join("p"), &pick, &Choices::default(), &adapters::claude::Claude);
    (claude, format!("{:?}", ctx.out))
}

#[test]
fn leaves_out_a_plugin_that_the_computer_has_on() {
    let root = scratch("skip-on");
    write(&root.join("home/.claude/settings.json"), r#"{"enabledPlugins":{"tool@s":true,"big@s":false}}"#);
    let (values, said) = picked(&root, &["big@s", "tool@s"]);
    assert_eq!(values, json!({"enabledPlugins":{"big@s":true}}));
    assert!(said.contains("on already"));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn leaves_out_a_plugin_when_another_brings_all_its_skills() {
    let root = scratch("skip-covered");
    let (values, _) = picked(&root, &["small@s", "big@s", "tool@s"]);
    assert_eq!(values, json!({"enabledPlugins":{"big@s":true,"tool@s":true}}));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn leaves_out_a_plugin_when_core_and_a_parent_folder_bring_all_its_skills() {
    let root = scratch("skip-parent");
    fs::create_dir_all(root.join(".git")).unwrap();
    skill(&root.join("home/.claude/skills"), "a", "a");
    skill(&root.join(".claude/skills"), "b", "b");
    assert_eq!(picked(&root, &["small@s"]).0, json!({}));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn turns_off_the_same_loose_copy_and_keeps_a_different_one() {
    let root = scratch("skip-twice");
    skill(&root.join("home/.claude/skills"), "a", "a");
    skill(&root.join("home/.claude/skills"), "b", "my own b");
    let (values, _) = picked(&root, &["big@s"]);
    assert_eq!(values, json!({"enabledPlugins":{"big@s":true},"skillOverrides":{"a":"off"}}));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_skill_that_is_off_does_not_count_as_loaded() {
    let root = scratch("skip-off");
    skill(&root.join("home/.claude/skills"), "a", "a");
    skill(&root.join("home/.claude/skills"), "b", "b");
    write(&root.join("home/.claude/settings.json"), r#"{"skillOverrides":{"a":"off"}}"#);
    let (values, _) = picked(&root, &["small@s"]);
    assert_eq!(values, json!({"enabledPlugins":{"small@s":true},"skillOverrides":{"b":"off"}}));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn reads_the_plugins_and_skills_of_codex() {
    let root = scratch("skip-codex");
    let stack = stack(&root);
    write(&root.join("home/.codex/config.toml"), "[plugins.\"tool@s\"]\nenabled = true\n");
    skill(&root.join("home/.agents/skills"), "a", "a");
    skill(&root.join("home/.agents/skills"), "b", "b");
    let mut ctx = Ctx::new(env(&root), "mode", false).unwrap();
    let pick = json!({"plugins": ["big@s", "small@s", "tool@s"], "offPlugins": []});
    let values = agent_values(&mut ctx, &stack, &root.join("p"), &pick, &Choices::default(), &adapters::codex::Codex);
    assert_eq!(values["plugins"], json!({"big@s":{"enabled":true}}));
    fs::remove_dir_all(root).unwrap();
}

fn chosen(root: &Path, plugins: &[&str], choices: Value) -> (Value, Value) {
    let stack = stack(root);
    let mut ctx = Ctx::new(env(root), "mode", false).unwrap();
    let pick = json!({"plugins": plugins, "offPlugins": []});
    let choices = Choices::from_json(&choices).unwrap();
    let values = agent_values(&mut ctx, &stack, &root.join("p"), &pick, &choices, &adapters::claude::Claude);
    (values, ctx.domain.duplicates.remove(0))
}

fn outside_plugin(root: &Path) {
    let folder = root.join("home/.claude/plugins/cache/pack");
    skill(&folder.join("skills"), "a", "another a");
    write(&root.join("home/.claude/settings.json"), r#"{"enabledPlugins":{"pack@out":true}}"#);
    let list = json!({"plugins": {"pack@out": [{"installPath": folder}]}});
    write(&root.join("home/.claude/plugins/installed_plugins.json"), &list.to_string());
}

#[test]
fn reports_a_skill_that_an_outside_plugin_and_the_mode_both_bring() {
    let root = scratch("skip-report");
    outside_plugin(&root);
    let (_, found) = chosen(&root, &["big@s"], json!({}));
    let copies: Vec<_> = found["skills"].as_array().unwrap().iter().collect();
    assert_eq!(
        copies.iter().map(|c| (&c["from"], &c["adds"], &c["same"])).collect::<Vec<_>>(),
        [(&json!("pack"), &json!(false), &json!(false)), (&json!("big"), &json!(true), &json!(true)),]
    );
    assert_eq!(found["plugins"][0]["others"], json!(["big@s"]));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn follows_the_choices_of_the_user() {
    let root = scratch("skip-choices");
    outside_plugin(&root);
    skill(&root.join("home/.claude/skills"), "b", "b");
    let choices = json!({"add": {"small@s": true, "tool@s": false}, "off": ["pack@out"], "loose": {"b": true}});
    let (values, found) = chosen(&root, &["big@s", "small@s", "tool@s"], choices);
    assert_eq!(values, json!({"enabledPlugins":{"big@s":true,"small@s":true,"pack@out":false}}));
    assert_eq!(found["plugins"][0]["on"], json!(false));
    assert!(Choices::from_json(&json!({"add": {"x": 1}})).is_err());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn the_same_mode_keeps_the_choices_of_the_last_time() {
    let mut row = ProjectMode::new(Path::new("/p"));
    row.name = Some("engineering".into());
    row.duplicates = json!({"add": {"small@s": false}, "off": ["pack@out"], "loose": {"b": true}});
    let row = ProjectMode::from_json(&row.to_json());
    let mut ask = ModeAsk::default();
    assert_eq!(Choices::of(&ask, "engineering", Some(&row)).to_json(), row.duplicates);
    let none = Choices::default().to_json();
    assert_eq!(Choices::of(&ask, "design", Some(&row)).to_json(), none);
    ask.duplicates = Some(Choices::default());
    assert_eq!(Choices::of(&ask, "engineering", Some(&row)).to_json(), none);
}

fn codex(root: &Path) -> (Value, Value) {
    let stack = stack(root);
    let mut ctx = Ctx::new(env(root), "mode", false).unwrap();
    let pick = json!({"plugins": ["big@s"], "offPlugins": []});
    let dir = root.join("p");
    let values = agent_values(&mut ctx, &stack, &dir, &pick, &Choices::default(), &adapters::codex::Codex);
    (values["skillsOff"].clone(), ctx.domain.duplicates.remove(0)["skills"].clone())
}

#[test]
fn codex_turns_off_only_the_copy_that_is_in_the_project() {
    let root = scratch("skip-codex-off").canonicalize().unwrap();
    skill(&root.join("p/.agents/skills"), "a", "a");
    skill(&root.join("home/.agents/skills"), "b", "b");
    std::os::unix::fs::symlink(root.join("home/.agents/skills/b"), root.join("p/.agents/skills/b")).unwrap();
    let (off, copies) = codex(&root);
    assert_eq!(off, json!([root.join("p/.agents/skills/a/SKILL.md")]));
    let loose: Vec<_> = copies.as_array().unwrap().iter().filter(|c| c["plugin"].is_null()).collect();
    assert!(loose.iter().all(|c| c["locked"] == json!(c["name"] != "a") && c["on"] == c["locked"]));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_codex_switch_of_another_project_does_not_count_here() {
    let root = scratch("skip-codex-other").canonicalize().unwrap();
    skill(&root.join("p/.agents/skills"), "a", "a");
    skill(&root.join("other/.agents/skills"), "a", "a");
    let config = |project: &str| {
        let file = root.join(project).join(".agents/skills/a/SKILL.md");
        let text = format!("[[skills.config]]\npath = {:?}\nenabled = false\n", file.display().to_string());
        write(&root.join("home/.codex/config.toml"), &text);
    };
    config("other");
    assert_eq!(codex(&root).0, json!([root.join("p/.agents/skills/a/SKILL.md")]));
    config("p");
    assert_eq!(codex(&root).0, Value::Null);
    fs::remove_dir_all(root).unwrap();
}
