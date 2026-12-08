use super::*;
use mode::project_files::ProjectEdit;
use staged_files::Edit;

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
    let edit = Edit::computer(mcp_servers::HISTORY, "added the MCP server x to Codex").write(&file, "[mcp_servers.x]\ncommand = \"x\"\n", 0o600);
    assert!(apply_with(env(&dir), &edit, None).ok);
    assert!(file.is_file());
    crate::undo(env(&dir), Path::new("")).unwrap();
    assert!(!file.exists());
    let _ = fs::remove_dir_all(&dir);
}
