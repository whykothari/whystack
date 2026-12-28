use super::*;
use run_acts::{Undo, run_act, run_undo, undo_after_replace};
use tests::scratch;

fn words(w: &[&str]) -> Vec<String> {
    w.iter().map(|s| s.to_string()).collect()
}

fn claude(w: &[&str]) -> Act {
    Act::Run { program: "claude".into(), args: words(w), dir: None, stdin: None }
}

#[test]
fn each_act_gives_an_undo_that_puts_the_old_state_back() {
    let dir = scratch("undo-acts");
    let state = dir.join("state");
    let (src, dst) = (dir.join("src"), dir.join("dst"));
    fs::write(&src, "stack").unwrap();
    fs::write(&dst, "mine").unwrap();
    let mut out = Vec::new();
    let undo = run_act(&Act::Link { src: src.clone(), dst: dst.clone() }, &state, &mut out).unwrap();
    assert!(matches!(&undo, Undo::IfLink { then, .. } if matches!(**then, Undo::Put { .. })));
    assert_eq!(Undo::from_json(&undo.to_json()), Some(undo.clone()));
    run_undo(&undo, &state, &mut out).unwrap();
    assert_eq!(fs::read_to_string(&dst).unwrap(), "mine");
    fs::remove_file(&dst).unwrap();
    let undo = run_act(&Act::Link { src: src.clone(), dst: dst.clone() }, &state, &mut out).unwrap();
    let unlink = Undo::Act(Act::Unlink { path: dst.clone() });
    assert_eq!(undo, Undo::IfLink { path: dst.clone(), now: Some(src.clone()), then: Box::new(unlink) });
    assert_eq!(Undo::from_json(&undo.to_json()), Some(undo.clone()));
    let back = run_act(&Act::Unlink { path: dst.clone() }, &state, &mut out).unwrap();
    let relink = Undo::Act(Act::Link { src: src.clone(), dst: dst.clone() });
    assert_eq!(back, Undo::IfLink { path: dst.clone(), now: None, then: Box::new(relink) });
    assert_eq!(Undo::from_json(&back.to_json()), Some(back));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_claude_mcp_add_is_undone_by_a_remove() {
    let undo = run_acts::undo_of_run("claude", &words(&["mcp", "add-json", "--scope", "local", "docs", "-"]), &None);
    let remove = Act::Run {
        program: "claude".into(),
        args: words(&["mcp", "remove", "--scope", "local", "docs"]),
        dir: None,
        stdin: None,
    };
    assert_eq!(undo, Undo::Act(remove));
    assert_eq!(Undo::from_json(&undo.to_json()), Some(undo));
    assert!(matches!(run_acts::undo_of_run("claude", &words(&["plugin", "install", "x"]), &None), Undo::Keep(_)));
}

#[test]
fn an_undo_keeps_a_file_that_took_the_place_of_a_link() {
    let dir = scratch("undo-own-file");
    let state = dir.join("state");
    let (src, dst) = (dir.join("src"), dir.join("dst"));
    fs::write(&src, "stack").unwrap();
    fs::write(&dst, "old").unwrap();
    let mut out = Vec::new();
    let put_back = run_act(&Act::Link { src: src.clone(), dst: dst.clone() }, &state, &mut out).unwrap();
    fs::remove_file(&dst).unwrap();
    fs::write(&dst, "mine").unwrap();
    out.clear();
    run_undo(&put_back, &state, &mut out).unwrap();
    assert_eq!(fs::read_to_string(&dst).unwrap(), "mine");
    let unlink = Undo::Act(Act::Unlink { path: dst.clone() });
    run_undo(&unlink, &state, &mut out).unwrap();
    assert_eq!(fs::read_to_string(&dst).unwrap(), "mine");
    assert_eq!(out.len(), 2);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_replaced_claude_server_is_put_back_by_the_undo_copy() {
    let remove = claude(&["mcp", "remove", "--scope", "local", "docs"]);
    let add = claude(&["mcp", "add-json", "--scope", "local", "docs", "-"]);
    let undo = run_acts::undo_of_run("claude", &words(&["mcp", "add-json", "--scope", "local", "docs", "-"]), &None);
    assert!(matches!(undo_after_replace(&[remove], &add, undo.clone()), Undo::Keep(_)));
    let other = claude(&["mcp", "remove", "--scope", "local", "web"]);
    assert_eq!(undo_after_replace(&[other], &add, undo.clone()), undo);
}

#[test]
fn an_undo_keeps_a_link_that_points_elsewhere_now() {
    let dir = scratch("undo-repointed");
    let state = dir.join("state");
    let (src, mine, dst) = (dir.join("src"), dir.join("mine"), dir.join("dst"));
    fs::write(&src, "stack").unwrap();
    fs::write(&mine, "mine").unwrap();
    let mut out = Vec::new();
    let undo = run_act(&Act::Link { src: src.clone(), dst: dst.clone() }, &state, &mut out).unwrap();
    fs::remove_file(&dst).unwrap();
    std::os::unix::fs::symlink(&mine, &dst).unwrap();
    run_undo(&undo, &state, &mut out).unwrap();
    assert_eq!(fs::read_link(&dst).unwrap(), mine);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn an_undo_of_an_unlink_keeps_a_new_link() {
    let dir = scratch("undo-unlink-new");
    let state = dir.join("state");
    let (src, mine, dst) = (dir.join("src"), dir.join("mine"), dir.join("dst"));
    fs::write(&src, "stack").unwrap();
    fs::write(&mine, "mine").unwrap();
    std::os::unix::fs::symlink(&src, &dst).unwrap();
    let mut out = Vec::new();
    let undo = run_act(&Act::Unlink { path: dst.clone() }, &state, &mut out).unwrap();
    std::os::unix::fs::symlink(&mine, &dst).unwrap();
    run_undo(&undo, &state, &mut out).unwrap();
    assert_eq!(fs::read_link(&dst).unwrap(), mine);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_role_plugin_install_has_a_plugin_undo() {
    let install = claude(&["plugin", "install", "eng@stack", "--scope", "user"]);
    let uninstall = claude(&["plugin", "uninstall", "eng@stack", "--scope", "user"]);
    let undo = run_acts::undo_of_run("claude", &words(&["plugin", "install", "eng@stack", "--scope", "user"]), &None);
    assert_eq!(undo, Undo::Plugin { id: "eng@stack".into(), scope: "user".into(), reinstall: false });
    assert_eq!(Undo::from_json(&undo.to_json()), Some(undo.clone()));
    let again = undo_after_replace(&[uninstall], &install, undo);
    assert_eq!(again, Undo::Plugin { id: "eng@stack".into(), scope: "user".into(), reinstall: true });
    assert_eq!(Undo::from_json(&again.to_json()), Some(again));
}

#[test]
fn a_failed_run_takes_back_a_plugin_that_it_added() {
    let add = |program: &str| Act::Run {
        program: program.into(),
        args: words(&["plugin", "add", "docs@stack"]),
        dir: None,
        stdin: None,
    };
    let remove =
        Act::Run { program: "tool".into(), args: words(&["plugin", "remove", "docs@stack"]), dir: None, stdin: None };
    let undo = run_acts::undo_of_run("tool", &words(&["plugin", "add", "docs@stack"]), &None);
    assert_eq!(undo, Undo::AfterFail(remove.clone()));
    assert_eq!(Undo::from_json(&undo.to_json()), Some(undo.clone()));
    assert_eq!(undo_after_replace(&[], &add("tool"), undo.clone()), undo);
    assert!(matches!(undo_after_replace(&[remove], &add("tool"), undo), Undo::Keep(_)));
}
