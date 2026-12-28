use super::project_versions::{answer, refresh_all};
use super::*;
use crate::device::Link;
use crate::mode::ProjectMode;

fn put(root: &Path, path: &str, text: &str) {
    let full = root.join(path);
    fs::create_dir_all(full.parent().unwrap()).unwrap();
    fs::write(full, text).unwrap();
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("whystack-settle-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    put(&dir, "stack/skills/note/SKILL.md", "---\nname: note\ndescription: d\n---\n\nHi\n");
    put(&dir, "stack/roles/r/r/r.toml", "inherit = []\nskills = [\"note\"]\n");
    put(&dir, "stack/roles/r/r/plugin.json", "{\"name\":\"r\",\"version\":\"0.1.0\"}\n");
    put(
        &dir,
        "stack/.claude-plugin/marketplace.json",
        "{\"name\":\"m\",\"plugins\":[{\"name\":\"r\",\"source\":\"./roles/r/r\"}]}",
    );
    fs::create_dir_all(dir.join("home")).unwrap();
    fs::canonicalize(&dir).unwrap()
}

fn env(dir: &Path) -> Env {
    Env {
        home: dir.join("home"),
        stack: Stack::load(&dir.join("stack")).unwrap(),
        state: dir.join("state"),
        workspaces: Vec::new(),
        added: Vec::new(),
        bin: None,
    }
}

fn text(dir: &Path, path: &str) -> String {
    fs::read_to_string(dir.join(path)).unwrap_or_default()
}

fn edit(dir: &Path) {
    put(dir, "stack/skills/note/SKILL.md", "---\nname: note\ndescription: d\n---\n\nHello\n");
}

#[test]
fn link_sets_the_version_before_it_copies_the_skill() {
    let dir = scratch("link");
    put(&dir, "stack/roles/core/core/core.toml", "skills = [\"note\"]\n");
    let link = dir.join("home/.agents/skills/note");
    let done = apply_with(env(&dir), &Link { dry: false }, None);
    assert!(done.ok, "{:?}", done.out);
    assert!(!text(&dir, "stack/skills/note/SKILL.md").contains("version"));
    edit(&dir);
    let done = apply_with(env(&dir), &Link { dry: false }, None);
    assert!(lines(&done.out).contains("set new versions: note 0.1.0 to 0.1.1, r 0.1.0 to 0.1.1"), "{:?}", done.out);
    assert!(text(&dir, "stack/roles/r/r/skills/note/SKILL.md").contains("version: \"0.1.1\""));
    assert_eq!(text(&dir, "stack/roles/r/r/plugin.json"), "{\"name\":\"r\",\"version\":\"0.1.1\"}\n");
    assert!(!lines(&apply_with(env(&dir), &Link { dry: false }, None).out).contains("versions"));
    assert!(link.is_symlink());
    crate::undo(env(&dir), Path::new("")).unwrap();
    assert!(!link.is_symlink());
    assert!(text(&dir, "stack/skills/note/SKILL.md").contains("0.1.1"));
    assert!(pending(&env(&dir)).is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_dry_run_only_says_the_new_version() {
    let dir = scratch("dry");
    record(&env(&dir).stack, &dir.join("state")).unwrap();
    edit(&dir);
    let before = (text(&dir, "stack/skills/note/SKILL.md"), text(&dir, "state/versions.json"));
    let done = apply_with(env(&dir), &Link { dry: true }, None);
    assert!(lines(&done.out).contains("would set new versions: note 0.1.0 to 0.1.1"), "{:?}", done.out);
    assert_eq!(before, (text(&dir, "stack/skills/note/SKILL.md"), text(&dir, "state/versions.json")));
    assert_eq!(text(&dir, "stack/roles/r/r/skills/note/SKILL.md"), "");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_stale_plan_sets_no_version() {
    let dir = scratch("stale");
    record(&env(&dir).stack, &dir.join("state")).unwrap();
    edit(&dir);
    let done = apply_with(env(&dir), &Link { dry: false }, Some("another sum"));
    assert!(done.stale);
    assert!(!text(&dir, "stack/skills/note/SKILL.md").contains("version"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn an_edited_registry_item_loses_its_row() {
    let dir = scratch("yours");
    let (stack, state) = (env(&dir).stack, dir.join("state"));
    let row = lock::Row { shop: "shop".into(), entry: "note".into(), commit: "c1".into(), tree: String::new() };
    lock::write(&stack.root, &lock::Rows::from([("skills/note".to_string(), row)])).unwrap();
    record(&stack, &state).unwrap();
    edit(&dir);
    let said = lines(&settle(&stack, &state).unwrap());
    assert!(said.contains("you edited note, so it is now yours. shop no longer updates it"), "{said}");
    assert!(lock::read(&stack.root).unwrap().is_empty());
    assert!(pending(&env(&dir)).is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_project_shows_its_new_versions_and_the_other_projects() {
    let dir = scratch("project");
    let env = env(&dir);
    let rows: Vec<ProjectMode> = ["one", "two"]
        .iter()
        .map(|name| {
            fs::create_dir_all(dir.join(name)).unwrap();
            let mut row = ProjectMode::new(&dir.join(name));
            row.name = Some("r".into());
            row
        })
        .collect();
    record(&env.stack, &env.state).unwrap();
    registry::refresh(&env.stack, &[]).unwrap();
    assert_eq!(answer(&env, &rows, &dir.join("one")).unwrap()["stale"], false);
    edit(&dir);
    let found = answer(&env, &rows, &dir.join("one")).unwrap();
    assert_eq!(found["stale"], true);
    assert_eq!(found["projects"], json!(["two"]));
    assert_eq!(
        found["items"][0],
        json!({"kind":"skill","name":"note","from":"0.1.0","to":"0.1.1","level":"patch","becameYours":false})
    );
    assert_eq!(answer(&env, &rows, &dir.join("three")).unwrap()["mode"], Value::Null);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_failed_write_puts_back_the_row_and_the_numbers() {
    use std::os::unix::fs::PermissionsExt;
    let dir = scratch("rollback");
    let (stack, state) = (env(&dir).stack, dir.join("state"));
    let row = lock::Row { shop: "shop".into(), entry: "note".into(), commit: "c1".into(), tree: String::new() };
    lock::write(&stack.root, &lock::Rows::from([("skills/note".to_string(), row)])).unwrap();
    record(&stack, &state).unwrap();
    edit(&dir);
    let files = ["stack/whystack.lock", "stack/skills/note/SKILL.md", "state/versions.json"];
    let before = files.map(|file| text(&dir, file));
    let role = dir.join("stack/roles/r/r");
    fs::set_permissions(&role, fs::Permissions::from_mode(0o555)).unwrap();
    let error = settle(&stack, &state).unwrap_err();
    fs::set_permissions(&role, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(error.contains("no version changed"), "{error}");
    assert_eq!(before, files.map(|file| text(&dir, file)));
    assert!(!settle(&stack, &state).unwrap().is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_registry_role_gets_the_new_skill_text_but_no_new_number() {
    let dir = scratch("copy");
    let (stack, state) = (env(&dir).stack, dir.join("state"));
    let row = lock::Row { shop: "shop".into(), entry: "r".into(), commit: "c1".into(), tree: String::new() };
    lock::write(&stack.root, &lock::Rows::from([("roles/r".to_string(), row)])).unwrap();
    record(&stack, &state).unwrap();
    edit(&dir);
    settle(&stack, &state).unwrap();
    assert!(text(&dir, "stack/roles/r/r/skills/note/SKILL.md").contains("Hello"));
    assert!(text(&dir, "stack/roles/r/r/plugin.json").contains("0.1.0"));
    assert!(lock::read(&stack.root).unwrap().contains_key("roles/r"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn refresh_updates_every_project_and_goes_on_after_a_failure() {
    let dir = scratch("every");
    put(&dir, "stack/roles/r/sub/sub.toml", "inherit = [\"r\"]\nskills = []\n");
    put(&dir, "stack/roles/r/other/other.toml", "inherit = []\nskills = []\n");
    put(&dir, "state/connected.json", "{\"connected\":[\"cursor\"],\"seen\":[\"cursor\"],\"events\":[],\"moved\":[]}");
    for (name, mode) in [("bad", "r"), ("one", "r"), ("three", "other"), ("two", "sub")] {
        fs::create_dir_all(dir.join(name)).unwrap();
        let ask = crate::mode::ModeAsk { name: Some(mode.into()), dir: dir.join(name), ..Default::default() };
        let done = apply_with(env(&dir), &ask, None);
        assert!(done.ok, "{:?}", done.out);
    }
    let rows = || crate::mode::project_modes::all(&whystack_base::database::open_in(&dir.join("state")).unwrap());
    let before = rows().unwrap();
    assert_eq!(answer(&env(&dir), &before, &dir.join("one")).unwrap()["projects"], json!(["bad", "two"]));
    let skills = |name: &str| rows().unwrap().iter().find(|r| r.dir == dir.join(name)).unwrap().agents.clone();
    let (one, two) = (skills("one"), skills("two"));
    put(&dir, "stack/skills/extra/SKILL.md", "---\nname: extra\ndescription: d\n---\n");
    put(&dir, "stack/roles/r/r/r.toml", "inherit = []\nskills = [\"note\", \"extra\"]\n");
    put(&dir, "bad/.whystack/config.toml", "mode = [");
    let done = refresh_all(|| Ok(env(&dir)), &before, "r").unwrap();
    assert_eq!((&done["ok"], &done["failed"]), (&json!(false), &json!(["bad"])), "{done}");
    let output = done["output"].as_str().unwrap();
    assert!(output.contains("could not update bad") && output.contains("updated one"), "{output}");
    assert_ne!(skills("one"), one, "the project has the new skill");
    assert_ne!(skills("two"), two, "a project whose mode inherits it has the new skill");
    assert!(!output.contains("three"));
    let _ = fs::remove_dir_all(&dir);
}
