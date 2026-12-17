use super::*;
use crate::staged_files::Edit;
use project_files::ProjectEdit;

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

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("whystack-edit-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("p")).unwrap();
    fs::canonicalize(&dir).unwrap()
}

#[test]
fn a_page_edit_gets_a_record_and_an_undo() {
    let dir = scratch("write");
    let project = dir.join("p");
    let file = project.join("AGENTS.md");
    fs::write(&file, "old\n").unwrap();
    let edit = Edit::project(mode::HISTORY, &project, "changed AGENTS.md on the page").write(&file, "new\n", 0o644);
    assert!(apply_with(env(&dir), &ProjectEdit(edit), None).ok);
    assert_eq!(fs::read_to_string(&file).unwrap(), "new\n");
    let db = whystack_base::database::open_in(&dir.join("state")).unwrap();
    assert!(undo_files::can_undo(&db, &project.display().to_string()).is_some());
    drop(db);
    crate::undo(env(&dir), &project).unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), "old\n");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn undo_refuses_a_new_checkout_at_the_path_of_the_mode_owner() {
    let dir = scratch("owner");
    let project = dir.join("p");
    let file = project.join("AGENTS.md");
    fs::create_dir_all(&project).unwrap();
    fs::write(&file, "old\n").unwrap();
    let edit = Edit::project(mode::HISTORY, &project, "changed AGENTS.md on the page").write(&file, "new\n", 0o644);
    assert!(apply_with(env(&dir), &ProjectEdit(edit), None).ok);
    let db = whystack_base::database::open_in(&dir.join("state")).unwrap();
    db.execute(&format!("UPDATE {} SET before = jsonb_set(before, '$.id', 'gone')", mode::HISTORY), []).unwrap();
    drop(db);
    assert!(crate::undo(env(&dir), &project).is_err());
    assert_eq!(fs::read_to_string(&file).unwrap(), "new\n");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_plain_project_edit_keeps_the_project_id() {
    let dir = scratch("plain");
    let project = dir.join("p");
    let file = project.join(".claude/settings.local.json");
    fs::create_dir_all(&project).unwrap();
    let edit = Edit::project(mode::HISTORY, &project, "set a plugin").write(&file, "{}\n", 0o600);
    assert!(apply_with(env(&dir), &edit, None).ok);
    let db = whystack_base::database::open_in(&dir.join("state")).unwrap();
    let row = change_history::newest(&db, &project.display().to_string()).unwrap().unwrap();
    assert_eq!(row.before.unwrap()["id"].as_str(), whystack_projects::git_worktrees::project_id(&project).as_deref());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_page_delete_removes_empty_folders_and_undo_makes_the_file_again() {
    let dir = scratch("delete");
    let project = dir.join("p");
    let file = project.join(".claude/rules/a.md");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, "rule\n").unwrap();
    let edit = Edit::project(mode::HISTORY, &project, "deleted a.md on the page").remove(&file, &project);
    assert_eq!(edit.prune, vec![project.join(".claude/rules"), project.join(".claude")]);
    assert!(apply_with(env(&dir), &ProjectEdit(edit), None).ok);
    assert!(!project.join(".claude").exists() && project.is_dir());
    crate::undo(env(&dir), &project).unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), "rule\n");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_computer_edit_uses_the_computer_undo() {
    let dir = scratch("computer");
    let file = dir.join("home/.codex/config.toml");
    let edit = Edit::computer(mcp_servers::HISTORY, "added the MCP server x to Codex").write(
        &file,
        "[mcp_servers.x]\ncommand = \"x\"\n",
        0o600,
    );
    assert!(apply_with(env(&dir), &edit, None).ok);
    assert!(file.is_file());
    crate::undo(env(&dir), Path::new("")).unwrap();
    assert!(!file.exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn finds_a_secret_in_the_old_settings() {
    let mut row = ProjectMode::new(Path::new("/p"));
    let old = |path: Value, value: Value| json!([{ "path": path, "had": true, "value": value }]);
    row.set("codex", "old", old(json!(["mcp_servers", "github", "http_headers", "Authorization"]), json!("Bearer x")));
    assert_eq!(row.secret_old().as_deref(), Some("mcp_servers.github.http_headers.Authorization"));
    row.set("codex", "old", old(json!(["mcp_servers", "github"]), json!({ "env": { "GITHUB_TOKEN": "x" } })));
    assert_eq!(row.secret_old().as_deref(), Some("mcp_servers.github.env.GITHUB_TOKEN"));
    row.set("codex", "old", old(json!(["mcp_servers", "x", "http_headers", "X-API-Key"]), json!("sk")));
    assert_eq!(row.secret_old().as_deref(), Some("mcp_servers.x.http_headers.X-API-Key"));
    row.set("codex", "old", old(json!(["mcp_servers", "x"]), json!({ "env": { "accessKey": "a" } })));
    assert_eq!(row.secret_old().as_deref(), Some("mcp_servers.x.env.accessKey"));
    row.set("codex", "old", json!([{ "path": ["env", "API_TOKEN"], "had": false, "value": null }]));
    row.set("claude", "old", old(json!(["enabledPlugins", "figma@whystack"]), json!(true)));
    assert_eq!(row.secret_old(), None);
}

#[test]
fn a_lost_key_drops_only_the_secret_old_values() {
    let mut row = ProjectMode::new(Path::new("/p"));
    let plain = json!({ "path": ["a"], "had": true, "value": 1, "wrote": 2 });
    let secret = json!({ "path": ["env", "API_TOKEN"], "had": true, "value": "t", "wrote": "u" });
    row.set("claude", "old", json!([plain, secret]));
    let sealed = row.seal(Some(&[1u8; 32])).unwrap();
    let kept = sealed.old("claude").unwrap();
    assert_eq!(kept[0], plain);
    assert!(!kept.to_string().contains("\"t\"") && kept[1]["wrote"] == json!("u"));
    assert_eq!(sealed.open(|| Some([1u8; 32])).unwrap().old("claude"), row.old("claude"));
    assert_eq!(
        sealed.open(|| Some([2u8; 32])).unwrap().old("claude").cloned(),
        Some(json!([plain, { "path": ["env", "API_TOKEN"], "had": false, "value": null, "wrote": "u" }]))
    );
    assert!(sealed.open(|| None).is_err());
}

#[test]
fn a_lost_written_seal_skips_the_whole_entry() {
    let mut row = ProjectMode::new(Path::new("/p"));
    let wrote = whystack_base::encryption::seal_value(&[1u8; 32], &json!("u")).unwrap();
    let plain = json!({ "path": ["a"], "had": true, "value": 1, "wrote": 2 });
    row.set("claude", "old", json!([plain, { "path": ["b"], "had": false, "value": null, "wrote": wrote }]));
    assert_eq!(row.open(|| Some([1u8; 32])).unwrap().old("claude").unwrap()[1]["wrote"], json!("u"));
    assert_eq!(row.open(|| Some([2u8; 32])).unwrap().old("claude").cloned(), Some(json!([plain])));
}

#[test]
fn a_written_value_is_no_old_secret() {
    let mut row = ProjectMode::new(Path::new("/p"));
    row.set("codex", "old", json!([{ "path": ["mcp_servers", "x"], "had": false, "value": null, "wrote": { "env": { "API_TOKEN": "t" } } }]));
    assert_eq!(row.secret_old(), None);
    let sealed = row.seal(Some(&[1u8; 32])).unwrap();
    assert!(!sealed.sealed());
}

#[test]
fn gives_claude_no_codex_only_plugin() {
    use crate::mode::adapters::ModeAdapter;
    let pick =
        json!({ "plugins": ["a@claude-plugins-official", "b@openai-curated"], "offPlugins": ["c@openai-curated"] });
    let values = crate::mode::adapters::claude::Claude.values(&pick);
    assert_eq!(values, json!({ "enabledPlugins": { "a@claude-plugins-official": true } }));
}
