use super::*;
use staged_files::{put, to_write, to_write_from};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("whystack-engine-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn change(path: &Path, orig: Option<&str>, new: Option<&str>) -> staged_files::Change {
    staged_files::Change {
        real: path.to_path_buf(),
        orig: orig.map(str::to_string),
        new: new.map(str::to_string),
        mode: 0o644,
        keep: Vec::new(),
    }
}

fn applied(db: &Connection, state: &Path, changes: &[staged_files::Change], status: &str) -> i64 {
    let id = change_history::begin(db, "mode_history", "/p", "mode", Some("engineering"), &[], None).unwrap();
    let key = change_history::key(state);
    for c in changes {
        let w = to_write(c).unwrap();
        change_history::add(db, id, &w.entry, key.as_ref()).unwrap();
        put(&w).unwrap();
    }
    if status != change_history::PENDING {
        change_history::finish(db, id, status, None).unwrap();
    }
    id
}

fn read(path: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn a_write_keeps_a_key_that_changed_after_the_plan() {
    let dir = scratch("merge");
    let file = dir.join("settings.json");
    fs::write(&file, "{\"mine\": 2, \"a\": 1}").unwrap();
    let w = to_write(&change(&file, Some("{\"a\": 1}"), Some("{\"a\": 1, \"b\": 3}"))).unwrap();
    put(&w).unwrap();
    assert_eq!(read(&file), json!({ "mine": 2, "a": 1, "b": 3 }));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn undo_puts_back_keys_and_removes_made_files() {
    let dir = scratch("undo");
    let state = dir.join("state");
    let db = whystack_base::database::open_in(&state).unwrap();
    let file = dir.join("settings.json");
    let made = dir.join("new.json");
    let list = dir.join("mcp-disabled.json");
    fs::write(&file, "{\"a\": 1}").unwrap();
    let id = applied(
        &db,
        &state,
        &[
            change(&file, Some("{\"a\": 1}"), Some("{\"a\": 2, \"b\": 3}")),
            change(&made, None, Some("{}")),
            change(&list, None, Some("[\"a\"]")),
        ],
        change_history::DONE,
    );
    assert!(undo_files::can_undo(&db, "/p").is_some());
    let mut value = read(&file);
    value["mine"] = json!(true);
    fs::write(&file, pretty(&value)).unwrap();
    let skipped = undo_files::revert_all(&db, &state, id).unwrap();
    assert!(skipped.is_empty(), "{skipped:?}");
    assert_eq!(read(&file), json!({ "a": 1, "mine": true }));
    assert!(!made.exists() && !list.exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn undo_skips_a_key_that_changed_after_the_apply() {
    let dir = scratch("skip");
    let state = dir.join("state");
    let db = whystack_base::database::open_in(&state).unwrap();
    let file = dir.join("settings.json");
    fs::write(&file, "{\"a\": 1}").unwrap();
    let id = applied(&db, &state, &[change(&file, Some("{\"a\": 1}"), Some("{\"a\": 2}"))], change_history::DONE);
    fs::write(&file, "{\"a\": 5}").unwrap();
    let skipped = undo_files::revert_all(&db, &state, id).unwrap();
    assert_eq!(skipped.len(), 1);
    assert_eq!(read(&file), json!({ "a": 5 }));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_stale_pending_record_rolls_back() {
    let dir = scratch("rollback");
    let state = dir.join("state");
    let db = whystack_base::database::open_in(&state).unwrap();
    let file = dir.join("whole.txt");
    fs::write(&file, "old").unwrap();
    let id = applied(&db, &state, &[change(&file, Some("old"), Some("new"))], change_history::PENDING);
    assert_eq!(fs::read_to_string(&file).unwrap(), "new");
    let said = undo_files::rollback_stale(&db, &state).unwrap();
    assert_eq!(said.len(), 1);
    assert_eq!(fs::read_to_string(&file).unwrap(), "old");
    assert!(change_history::pending(&db).unwrap().is_empty());
    let row = change_history::list(&db, "/p").unwrap().into_iter().find(|r| r.id == id).unwrap();
    assert_eq!(row.state, change_history::ROLLED_BACK);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn older_records_lose_their_copies() {
    let dir = scratch("copies");
    let state = dir.join("state");
    let db = whystack_base::database::open_in(&state).unwrap();
    let file = dir.join("a.txt");
    fs::write(&file, "one").unwrap();
    let first = applied(&db, &state, &[change(&file, Some("one"), Some("two"))], change_history::DONE);
    let second = applied(&db, &state, &[change(&file, Some("two"), Some("three"))], change_history::DONE);
    change_history::drop_copies(&db, "/p", Some(second)).unwrap();
    assert!(!change_history::has_copies(&db, first));
    assert!(change_history::has_copies(&db, second));
    assert_eq!(undo_files::can_undo(&db, "/p").map(|r| r.id), Some(second));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn undo_keeps_keys_that_an_agent_added_inside_a_new_object() {
    let dir = scratch("inner");
    let state = dir.join("state");
    let db = whystack_base::database::open_in(&state).unwrap();
    let file = dir.join("claude.json");
    fs::write(&file, "{\"projects\": {}}").unwrap();
    let id = applied(
        &db,
        &state,
        &[change(&file, Some("{\"projects\": {}}"), Some("{\"projects\": {\"/p\": {\"mcp\": {\"a\": 1}}}}"))],
        change_history::DONE,
    );
    fs::write(&file, "{\"projects\": {\"/p\": {\"mcp\": {\"a\": 1}, \"cost\": 3}}}").unwrap();
    let skipped = undo_files::revert_all(&db, &state, id).unwrap();
    assert!(skipped.is_empty(), "{skipped:?}");
    assert_eq!(read(&file), json!({ "projects": { "/p": { "cost": 3 } } }));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn undo_puts_back_a_null_value() {
    let dir = scratch("null");
    let state = dir.join("state");
    let db = whystack_base::database::open_in(&state).unwrap();
    let file = dir.join("settings.json");
    fs::write(&file, "{\"a\": null}").unwrap();
    let id = applied(&db, &state, &[change(&file, Some("{\"a\": null}"), Some("{\"a\": 2}"))], change_history::DONE);
    undo_files::revert_all(&db, &state, id).unwrap();
    assert_eq!(read(&file), json!({ "a": null }));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn undo_stops_when_it_cannot_read_a_copy() {
    let dir = scratch("nokey");
    let state = dir.join("state");
    let db = whystack_base::database::open_in(&state).unwrap();
    let file = dir.join("whole.txt");
    fs::write(&file, "password=old").unwrap();
    let id = applied(&db, &state, &[change(&file, Some("password=old"), Some("new"))], change_history::DONE);
    assert!(change_history::entries(&db, id, None).is_err());
    let wrong = [7u8; 32];
    let lost = change_history::entries(&db, id, Some(&wrong)).unwrap();
    assert!(lost[0].data.is_none() && lost[0].lost);
    assert_eq!(fs::read_to_string(&file).unwrap(), "new");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_plain_copy_needs_no_key() {
    let dir = scratch("plain");
    let state = dir.join("state");
    let db = whystack_base::database::open_in(&state).unwrap();
    let file = dir.join("whole.txt");
    fs::write(&file, "old").unwrap();
    let id = change_history::begin(&db, "mode_history", "/p", "mode", Some("engineering"), &[], None).unwrap();
    let w = to_write(&change(&file, Some("old"), Some("new"))).unwrap();
    change_history::add(&db, id, &w.entry, None).unwrap();
    put(&w).unwrap();
    change_history::finish(&db, id, change_history::DONE, None).unwrap();
    assert!(undo_files::can_undo(&db, "/p").is_some());
    let found = change_history::entries(&db, id, None).unwrap();
    assert!(!found[0].lost && found[0].data == Some(json!({ "old": "old" })));
    undo_files::revert_all(&db, &state, id).unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), "old");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_secret_copy_with_no_key_blocks_the_whole_undo() {
    let dir = scratch("halfkey");
    let state = dir.join("state");
    let db = whystack_base::database::open_in(&state).unwrap();
    let plain = dir.join("plain.txt");
    let secret = dir.join("secret.txt");
    fs::write(&plain, "old").unwrap();
    fs::write(&secret, "password=old").unwrap();
    let id = change_history::begin(&db, "mode_history", "/p", "mode", Some("engineering"), &[], None).unwrap();
    for (file, old) in [(&plain, "old"), (&secret, "password=old")] {
        let w = to_write(&change(file, Some(old), Some("new"))).unwrap();
        change_history::add(&db, id, &w.entry, None).unwrap();
        put(&w).unwrap();
    }
    change_history::finish(&db, id, change_history::DONE, None).unwrap();
    assert!(undo_files::can_undo(&db, "/p").is_none());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_crash_with_a_missing_copy_changes_no_file() {
    let dir = scratch("crashkey");
    let state = dir.join("state");
    let db = whystack_base::database::open_in(&state).unwrap();
    let plain = dir.join("plain.txt");
    let secret = dir.join("secret.txt");
    fs::write(&plain, "old").unwrap();
    fs::write(&secret, "password=old").unwrap();
    let id = change_history::begin(&db, "mode_history", "/p", "mode", Some("engineering"), &[], None).unwrap();
    for (file, old) in [(&plain, "old"), (&secret, "password=old")] {
        let w = to_write(&change(file, Some(old), Some("new"))).unwrap();
        change_history::add(&db, id, &w.entry, None).unwrap();
        put(&w).unwrap();
    }
    let said = undo_files::rollback_stale(&db, &state).unwrap();
    assert!(said[0].contains("changed no file"));
    assert_eq!(fs::read_to_string(&plain).unwrap(), "new");
    assert!(change_history::pending(&db).unwrap().is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn undo_makes_a_removed_file_again_with_its_mode() {
    use std::os::unix::fs::PermissionsExt;
    let dir = scratch("mode");
    let state = dir.join("state");
    let db = whystack_base::database::open_in(&state).unwrap();
    let file = dir.join("secret.json");
    fs::write(&file, "{}").unwrap();
    let mut gone = change(&file, Some("{}"), None);
    gone.mode = 0o600;
    let id = applied(&db, &state, &[gone], change_history::DONE);
    assert!(!file.exists());
    undo_files::revert_all(&db, &state, id).unwrap();
    assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_kept_key_wins_over_an_act() {
    let dir = scratch("keep");
    let file = dir.join("settings.json");
    fs::write(&file, "{\"on\": {\"x\": true}}").unwrap();
    let mut c = change(&file, Some("{\"on\": {\"x\": false}}"), Some("{\"on\": {\"x\": false}}"));
    c.keep = vec![vec!["on".to_string(), "x".to_string()]];
    put(&to_write(&c).unwrap()).unwrap();
    assert_eq!(read(&file), json!({ "on": { "x": false } }));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_file_that_appeared_after_the_plan_is_merged() {
    let dir = scratch("appeared");
    let file = dir.join("settings.json");
    fs::write(&file, "{\"theirs\": 1}").unwrap();
    let w = to_write(&change(&file, None, Some("{\"mine\": 2}"))).unwrap();
    put(&w).unwrap();
    assert_eq!(read(&file), json!({ "theirs": 1, "mine": 2 }));
    let text = dir.join("notes.txt");
    fs::write(&text, "theirs").unwrap();
    assert!(to_write(&change(&text, None, Some("mine"))).is_err());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn undo_of_a_made_file_keeps_what_the_user_added() {
    let dir = scratch("madekeys");
    let state = dir.join("state");
    let db = whystack_base::database::open_in(&state).unwrap();
    let made = dir.join("settings.local.json");
    let id = applied(
        &db,
        &state,
        &[change(&made, None, Some("{\"enabledPlugins\": {\"e@w\": true}}"))],
        change_history::DONE,
    );
    let mut value = read(&made);
    value["permissions"] = json!({ "allow": ["Bash(ls)"] });
    fs::write(&made, pretty(&value)).unwrap();
    let skipped = undo_files::revert_all(&db, &state, id).unwrap();
    assert!(skipped.is_empty(), "{skipped:?}");
    assert_eq!(read(&made), json!({ "permissions": { "allow": ["Bash(ls)"] } }));
    let id = applied(&db, &state, &[change(&dir.join("only.json"), None, Some("{\"a\": 1}"))], change_history::DONE);
    undo_files::revert_all(&db, &state, id).unwrap();
    assert!(!dir.join("only.json").exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn undo_puts_back_the_value_from_before_an_act() {
    let dir = scratch("beforeact");
    let state = dir.join("state");
    let db = whystack_base::database::open_in(&state).unwrap();
    let file = dir.join("settings.json");
    fs::write(&file, "{\"model\": \"x\"}").unwrap();
    let before = fs::read_to_string(&file).ok();
    fs::write(&file, "{\"model\": \"x\", \"enabledPlugins\": {\"e@w\": true}}").unwrap();
    let c = change(&file, Some("{\"model\": \"x\"}"), Some("{\"model\": \"x\", \"enabledPlugins\": {\"e@w\": false}}"));
    let id = change_history::begin(&db, "mode_history", "/p", "mode", Some("engineering"), &[], None).unwrap();
    let w = to_write_from(&c, Some(before)).unwrap();
    change_history::add(&db, id, &w.entry, change_history::key(&state).as_ref()).unwrap();
    put(&w).unwrap();
    change_history::finish(&db, id, change_history::DONE, None).unwrap();
    assert_eq!(read(&file)["enabledPlugins"]["e@w"], false);
    undo_files::revert_all(&db, &state, id).unwrap();
    assert_eq!(read(&file), json!({ "model": "x" }));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn undo_leaves_a_made_file_that_the_user_emptied_or_removed() {
    let dir = scratch("emptied");
    let state = dir.join("state");
    let db = whystack_base::database::open_in(&state).unwrap();
    let made = dir.join("config.toml");
    let id = applied(&db, &state, &[change(&made, None, Some("[a]\nb = 1\n"))], change_history::DONE);
    fs::write(&made, "# mine\n").unwrap();
    assert!(undo_files::revert_all(&db, &state, id).unwrap().is_empty());
    assert_eq!(fs::read_to_string(&made).unwrap(), "# mine\n");
    let gone = dir.join("gone.json");
    let id = applied(&db, &state, &[change(&gone, None, Some("{\"a\": 1}"))], change_history::DONE);
    fs::remove_file(&gone).unwrap();
    assert!(undo_files::revert_all(&db, &state, id).unwrap().is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn undo_of_a_kept_key_under_a_new_object_reports_nothing() {
    let dir = scratch("keptnew");
    let state = dir.join("state");
    let db = whystack_base::database::open_in(&state).unwrap();
    let file = dir.join("settings.json");
    fs::write(&file, "{\"model\": \"x\"}").unwrap();
    let mut c =
        change(&file, Some("{\"model\": \"x\"}"), Some("{\"model\": \"x\", \"enabledPlugins\": {\"e@w\": false}}"));
    c.keep = vec![vec!["enabledPlugins".into(), "e@w".into()]];
    let id = applied(&db, &state, &[c], change_history::DONE);
    let skipped = undo_files::revert_all(&db, &state, id).unwrap();
    assert!(skipped.is_empty(), "{skipped:?}");
    assert_eq!(read(&file), json!({ "model": "x" }));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn each_act_gives_an_undo_that_puts_the_old_state_back() {
    let dir = scratch("undo-acts");
    let state = dir.join("state");
    let (src, dst) = (dir.join("src"), dir.join("dst"));
    fs::write(&src, "stack").unwrap();
    fs::write(&dst, "mine").unwrap();
    let mut out = Vec::new();
    let undo = run_acts::run_act(&Act::Link { src: src.clone(), dst: dst.clone() }, &state, &mut out).unwrap();
    assert!(matches!(undo, run_acts::Undo::Put { .. }));
    assert_eq!(run_acts::Undo::from_json(&undo.to_json()), Some(undo.clone()));
    run_acts::run_undo(&undo, &state, &mut out).unwrap();
    assert_eq!(fs::read_to_string(&dst).unwrap(), "mine");
    fs::remove_file(&dst).unwrap();
    let undo = run_acts::run_act(&Act::Link { src: src.clone(), dst: dst.clone() }, &state, &mut out).unwrap();
    assert_eq!(undo, run_acts::Undo::Act(Act::Unlink { path: dst.clone() }));
    let back = run_acts::run_act(&Act::Unlink { path: dst.clone() }, &state, &mut out).unwrap();
    assert_eq!(back, run_acts::Undo::Act(Act::Link { src: src.clone(), dst: dst.clone() }));
    assert_eq!(run_acts::Undo::from_json(&back.to_json()), Some(back));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_claude_mcp_add_is_undone_by_a_remove() {
    let words = |w: &[&str]| w.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let undo = run_acts::undo_of_run("claude", &words(&["mcp", "add-json", "--scope", "local", "docs", "-"]), &None);
    let remove = Act::Run {
        program: "claude".into(),
        args: words(&["mcp", "remove", "--scope", "local", "docs"]),
        dir: None,
        stdin: None,
    };
    assert_eq!(undo, run_acts::Undo::Act(remove));
    assert_eq!(run_acts::Undo::from_json(&undo.to_json()), Some(undo));
    assert!(matches!(
        run_acts::undo_of_run("claude", &words(&["plugin", "install", "x"]), &None),
        run_acts::Undo::Keep(_)
    ));
}

#[test]
fn the_check_after_none_names_each_key_that_is_not_back() {
    let dir = scratch("left-over");
    let file = dir.join("settings.json");
    fs::write(&file, r#"{"a": 1, "b": {"c": 2}}"#).unwrap();
    let expect = |at: &[&str], value: Option<Value>| run_context::Expect {
        path: file.clone(),
        at: at.iter().map(|s| s.to_string()).collect(),
        value,
    };
    let left =
        plan_outcome::left_over(&[expect(&["a"], Some(json!(1))), expect(&["b", "c"], None), expect(&["d"], None)]);
    assert_eq!(left.len(), 1);
    assert!(left[0].contains("b.c"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_sum_changes_when_a_replaced_key_changes_but_not_for_other_keys() {
    let f = Path::new("/p/.claude/settings.local.json");
    let sum = |orig: &str| {
        let mut new: Value = serde_json::from_str(orig).unwrap();
        new["k"] = json!(5);
        plan_outcome::changes_text(&[change(f, Some(orig), Some(&new.to_string()))])
    };
    let base = sum(r#"{"k":1,"other":1}"#);
    assert_ne!(base, sum(r#"{"k":3,"other":1}"#));
    assert_eq!(base, sum(r#"{"k":1,"other":2,"agent":"new"}"#));
    let made = |new: &str| plan_outcome::changes_text(&[change(f, None, Some(new))]);
    assert_ne!(made(r#"{"k":5}"#), made(r#"{"k":6}"#));
    let gone = |orig: &str| plan_outcome::changes_text(&[change(f, Some(orig), None)]);
    assert_ne!(gone(r#"{"k":1}"#), gone(r#"{"k":2}"#));
}
