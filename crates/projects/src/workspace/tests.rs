use super::*;
use crate::files::{git_ignored, inside, looks_secret, read_file, setup_files, shown_files, writable};
use crate::project::markers;
use whystack_base::run_program::{self, Spec};

#[test]
fn a_worktree_is_no_project_of_its_own() {
    let space = worktree_space("space");
    let names: Vec<Value> = projects_in(&space, &[]).iter().map(|p| p["name"].clone()).collect();
    assert_eq!(names, vec![json!("main")]);
    fs::remove_dir_all(&space).unwrap();
}

fn git(dir: &Path, args: &[&str]) {
    let ok = run_program::run(
        Spec::new("git").arg("-C").arg(dir).args(["-c", "user.name=t", "-c", "user.email=t@example.com"]).args(args),
    )
    .unwrap()
    .ok;
    assert!(ok, "git {args:?}");
}

fn worktree_space(name: &str) -> PathBuf {
    let space = std::env::temp_dir().join(format!("whystack-{name}-{}", std::process::id()));
    fs::create_dir_all(space.join("main")).unwrap();
    let space = fs::canonicalize(&space).unwrap();
    let main = space.join("main");
    git(&main, &["init", "-q"]);
    git(&main, &["commit", "-q", "--allow-empty", "-m", "first"]);
    git(&main, &["worktree", "add", "-q", ".claude/worktrees/deep"]);
    git(&main, &["worktree", "add", "-q", "../side"]);
    space
}

#[test]
fn a_worktree_cannot_be_added_as_a_project() {
    let space = worktree_space("tree-add");
    let main = space.join("main");
    let refusal = worktree_refusal(&space.join("side")).unwrap();
    assert_eq!(refusal, format!("side is a worktree. Add its project {} instead.", short(&main)));
    assert!(worktree_refusal(&main.join(".claude/worktrees/deep")).is_some());
    assert_eq!(worktree_refusal(&main), None);
    fs::remove_dir_all(&space).unwrap();
}

#[test]
fn a_submodule_lists_its_worktrees() {
    let space = std::env::temp_dir().join(format!("whystack-subtree-{}", std::process::id()));
    fs::create_dir_all(space.join("lib")).unwrap();
    fs::create_dir_all(space.join("top")).unwrap();
    let space = fs::canonicalize(&space).unwrap();
    git(&space.join("lib"), &["init", "-q"]);
    git(&space.join("lib"), &["commit", "-q", "--allow-empty", "-m", "first"]);
    let top = space.join("top");
    git(&top, &["init", "-q"]);
    git(&top, &["-c", "protocol.file.allow=always", "submodule", "add", "-q", "../lib", "lib"]);
    git(&top.join("lib"), &["worktree", "add", "-q", "../../tree"]);
    assert_eq!(worktree_paths(&top.join("lib")), vec![space.join("tree")]);
    fs::remove_dir_all(&space).unwrap();
}

#[test]
fn a_project_lists_its_worktrees_as_children() {
    let space = worktree_space("trees");
    let rows = projects_in(&space, &[]);
    let names: Vec<Value> = rows.iter().map(|p| p["name"].clone()).collect();
    assert_eq!(names, vec![json!("main")]);
    let trees = rows[0]["worktrees"].as_array().unwrap();
    let names: Vec<Value> = trees.iter().map(|t| t["name"].clone()).collect();
    assert_eq!(names, vec![json!("deep"), json!("side")]);
    for tree in trees {
        assert_eq!(tree["worktree"], json!(true));
        assert_eq!(tree["main"], json!(short(&space.join("main"))));
        assert!(tree["worktrees"].is_null());
    }
    assert_eq!(trees[0]["dir"], json!(short(&space.join("main/.claude/worktrees/deep"))));
    fs::remove_dir_all(&space).unwrap();
}

#[test]
fn a_gone_worktree_is_not_listed() {
    let space = worktree_space("gone");
    fs::remove_dir_all(space.join("side")).unwrap();
    let rows = projects_in(&space, &[]);
    let names: Vec<Value> = rows[0]["worktrees"].as_array().unwrap().iter().map(|t| t["name"].clone()).collect();
    assert_eq!(names, vec![json!("deep")]);
    fs::remove_dir_all(&space).unwrap();
}

#[test]
fn a_worktree_of_a_listed_project_can_get_a_mode() {
    let space = worktree_space("tree-listed");
    let workspaces = [space.clone()];
    assert!(is_listed(&space.join("main/.claude/worktrees/deep"), &workspaces, &[]));
    assert!(is_listed(&space.join("side"), &workspaces, &[]));
    assert!(!is_listed(&space.join("side"), &[], &[]));
    let other = space.join("main/.claude/worktrees/fake");
    fs::create_dir_all(&other).unwrap();
    fs::write(other.join(".git"), format!("gitdir: {}\n", space.join("main/.git/worktrees/deep").display())).unwrap();
    assert!(!is_listed(&other, &workspaces, &[]));
    fs::remove_dir_all(&space).unwrap();
}

#[test]
fn a_picked_folder_shows_sub_projects_and_worktrees_under_their_project() {
    let space = std::env::temp_dir().join(format!("whystack-pick-{}", std::process::id()));
    fs::create_dir_all(space.join("app")).unwrap();
    let space = fs::canonicalize(&space).unwrap();
    git(&space.join("app"), &["init", "-q"]);
    git(&space.join("app"), &["commit", "-q", "--allow-empty", "-m", "first"]);
    git(&space.join("app"), &["worktree", "add", "-q", ".claude/worktrees/feature"]);
    fs::create_dir_all(space.join("acme/site/.git")).unwrap();

    let tree = folder_tree(&space);
    let projects = tree["projects"].as_array().unwrap();
    let names: Vec<&str> = projects.iter().map(|p| p["name"].as_str().unwrap()).collect();
    assert_eq!(names, vec!["acme", "app"]);
    assert_eq!(projects[0]["subs"][0]["name"], "site");
    assert_eq!(projects[1]["worktrees"][0]["name"], "feature");
    assert!(projects[1]["subs"].as_array().unwrap().is_empty());
    fs::remove_dir_all(&space).unwrap();
}

#[test]
fn a_folder_with_no_git_lists_its_git_repos_one_level_down() {
    let space = std::env::temp_dir().join(format!("whystack-nest-{}", std::process::id()));
    fs::create_dir_all(space.join("notes")).unwrap();
    fs::create_dir_all(space.join("acme/site/.git")).unwrap();
    fs::create_dir_all(space.join("acme/api/.whystack")).unwrap();
    fs::write(space.join("acme/api/.whystack/config.toml"), "mode = \"x\"\n").unwrap();
    fs::create_dir_all(space.join("acme/docs")).unwrap();
    fs::write(space.join("acme/docs/AGENTS.md"), "# Docs\n").unwrap();
    fs::create_dir_all(space.join("acme/src/lib/.git")).unwrap();
    fs::create_dir_all(space.join("repo/.git")).unwrap();
    fs::create_dir_all(space.join("repo/inner/.git")).unwrap();

    let names: Vec<Value> = projects_in(&space, &[]).iter().map(|p| p["name"].clone()).collect();
    assert_eq!(names, vec![json!("acme"), json!("acme/site"), json!("notes"), json!("repo")]);
    fs::remove_dir_all(&space).unwrap();
}

#[test]
fn a_listed_project_can_get_a_mode() {
    let space = std::env::temp_dir().join(format!("whystack-listed-{}", std::process::id()));
    for dir in [
        "work/notes/docs",
        "work/acme/site/.git",
        "work/acme/site/src",
        "work/repo/.git",
        "work/repo/inner/.git",
        "solo/blog/.git",
        "solo/drafts",
        "other",
    ] {
        fs::create_dir_all(space.join(dir)).unwrap();
    }
    let space = fs::canonicalize(&space).unwrap();
    let workspaces = [space.join("work")];
    let projects = [space.join("solo")];
    let listed = |d: &str| is_listed(&space.join(d), &workspaces, &projects);

    assert!(listed("work/notes"));
    assert!(listed("work/repo"));
    assert!(listed("solo"));
    assert!(listed("work/acme/site"));
    assert!(listed("solo/blog"));
    assert!(!listed("work"));
    assert!(!listed("work/notes/docs"));
    assert!(!listed("solo/drafts"));
    assert!(!listed("work/acme/site/src"));
    assert!(!listed("work/repo/inner"));
    assert!(!listed("other"));
    fs::remove_dir_all(&space).unwrap();
}

#[test]
fn keeps_a_line_that_is_no_full_path() {
    let (mut list, kept) = parse("relative/folder\n\n/work/a\n");
    assert_eq!(list, vec![PathBuf::from("/work/a")]);
    assert_eq!(kept, vec!["relative/folder".to_string()]);
    list.push(PathBuf::from("/work/b"));
    assert_eq!(parse(&joined(&list, &kept)), (list.clone(), kept.clone()));
    assert!(joined(&list, &kept).contains("relative/folder\n"));
}

#[test]
fn removes_only_the_one_missing_folder() {
    let gone = |n: &str| std::env::temp_dir().join(format!("whystack-gone-{}-{n}", std::process::id()));
    let mut list = vec![gone("a"), gone("b")];
    drop_folder(&mut list, &gone("a"));
    assert_eq!(list, vec![gone("b")]);
}

#[test]
fn removes_projects_and_the_empty_workspace() {
    let base = std::env::temp_dir().join(format!("whystack-off-{}", std::process::id()));
    let (a, b) = (base.join("work/a"), base.join("work/b"));
    for dir in [&a, &b, &base.join("solo")] {
        fs::create_dir_all(dir).unwrap();
    }
    let (mut workspaces, mut projects, mut hidden) = (vec![base.join("work")], vec![base.join("solo")], Vec::new());

    take_off(&[a.clone(), base.join("solo")], &mut workspaces, &mut projects, &mut hidden);
    assert_eq!(workspaces, [base.join("work")]);
    assert!(projects.is_empty());
    let names: Vec<Value> = projects_in(&workspaces[0], &hidden).iter().map(|p| p["name"].clone()).collect();
    assert_eq!(names, [json!("b")]);

    take_off(std::slice::from_ref(&b), &mut workspaces, &mut projects, &mut hidden);
    assert!(workspaces.is_empty());
    assert_eq!(hidden, [a.clone(), base.join("solo"), b]);
    assert!(a.is_dir());
    fs::remove_dir_all(&base).unwrap();
}

#[test]
fn does_not_read_through_a_link_out_of_the_project() {
    let base = std::env::temp_dir().join(format!("whystack-in-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let (root, out) = (base.join("repo"), base.join("out"));
    fs::create_dir_all(root.join("docs")).unwrap();
    fs::create_dir_all(&out).unwrap();
    std::os::unix::fs::symlink(&out, root.join(".claude")).unwrap();
    std::os::unix::fs::symlink(root.join("docs"), root.join(".codex")).unwrap();
    assert!(inside(&root, &root.join(".claude/settings.json")).is_err());
    assert!(inside(&root, &root.join(".codex/config.toml")).is_ok());
    assert!(inside(&root, &root.join("CLAUDE.md")).is_ok());
    for name in ["auth.json", ".env", ".env.local", "my-credentials.json"] {
        assert!(looks_secret(name), "{name}");
    }
    assert!(!looks_secret("config.toml"));
    std::os::unix::fs::symlink(&out, root.join(".github")).unwrap();
    fs::create_dir_all(out.join("prompts")).unwrap();
    fs::write(out.join("prompts/a.md"), "x").unwrap();
    fs::write(out.join("copilot-instructions.md"), "x").unwrap();
    fs::write(out.join("settings.json"), "{}").unwrap();
    let listed = setup_files(&root);
    assert!(listed.iter().all(|p| !p.starts_with(".github") && !p.starts_with(".claude")), "{listed:?}");
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn ignored_nested_file_is_found() {
    let root = std::env::temp_dir().join(format!("whystack-ign-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let init = run_program::run(Spec::new("git").arg("-C").arg(&root).args(["init", "-q"]));
    if !init.is_ok_and(|s| s.ok) {
        return;
    }
    fs::write(root.join(".gitignore"), "docs/\n").unwrap();
    assert!(git_ignored(&root, "docs/CLAUDE.md"));
    assert!(!git_ignored(&root, "src/CLAUDE.md"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn leaves_out_a_deleted_tracked_file() {
    let root = std::env::temp_dir().join(format!("whystack-del-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for dir in ["a", "b"] {
        fs::create_dir_all(root.join(dir)).unwrap();
        fs::write(root.join(dir).join("CLAUDE.md"), "x").unwrap();
    }
    let git = |args: &[&str]| run_program::run(Spec::new("git").arg("-C").arg(&root).args(args)).is_ok_and(|s| s.ok);
    if !git(&["init", "-q"]) || !git(&["add", "."]) {
        let _ = fs::remove_dir_all(&root);
        return;
    }
    fs::remove_file(root.join("a/CLAUDE.md")).unwrap();
    assert_eq!(setup_files(&root), ["b/CLAUDE.md"]);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn lists_only_setup_files() {
    let root = std::env::temp_dir().join(format!("whystack-ws-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for dir in [".claude/skills/x", "src", ".codex", ".claude/projects"] {
        fs::create_dir_all(root.join(dir)).unwrap();
    }
    for file in [
        "AGENTS.md",
        "src/main.rs",
        ".claude/settings.json",
        ".claude/skills/x/SKILL.md",
        ".codex/config.toml",
        ".claude/projects/log.jsonl",
    ] {
        fs::write(root.join(file), "x").unwrap();
    }
    let files = setup_files(&root);
    assert_eq!(files, [".claude/settings.json", ".claude/skills/x/SKILL.md", ".codex/config.toml", "AGENTS.md"]);
    assert_eq!(markers(&root), ["AGENTS.md", ".claude", ".codex"]);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn shows_the_whole_agent_setup() {
    let root = std::env::temp_dir().join(format!("whystack-shown-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let deep = ".agents/plugins/x/skills/y/references/a.md";
    let shown = [deep, ".claude/settings.local.json", ".codex/config.toml", ".whystack/config.toml", "AGENTS.md"];
    let hidden = [".env", ".claude/.env", ".codex/auth.json", ".claude/credentials.json", ".agents/secrets/a.md"];
    for file in shown.iter().chain(&hidden) {
        fs::create_dir_all(root.join(file).parent().unwrap()).unwrap();
        fs::write(root.join(file), "x").unwrap();
    }
    fs::write(root.join(".gitignore"), ".claude/\n.codex/\n.whystack/\n").unwrap();
    let _ = run_program::run(Spec::new("git").arg("-C").arg(&root).args(["init", "-q"]));
    for (to, link) in [("AGENTS.md", "CLAUDE.md"), (".env", "GEMINI.md"), (".agents", ".cursor")] {
        std::os::unix::fs::symlink(to, root.join(link)).unwrap();
    }
    let mut wanted = [&shown[..], &["CLAUDE.md", "GEMINI.md", ".cursor"]].concat();
    wanted.sort();
    assert_eq!(shown_files(&root), wanted);
    assert!(!setup_files(&root).contains(&deep.to_string()));
    let read = |path: &str| read_file(&root, path).unwrap();
    assert_eq!((&read(deep)["text"], &read(deep)["deletable"]), (&"x".into(), &false.into()));
    assert_eq!(read(".codex/config.toml")["editable"], true);
    assert_eq!((&read("CLAUDE.md")["text"], &read("CLAUDE.md")["editable"]), (&"x".into(), &false.into()));
    assert!(read("GEMINI.md")["text"].is_null() && read(".cursor")["text"].is_null());
    assert!(hidden.iter().all(|path| read_file(&root, path).is_err()));
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn writes_only_setup_files() {
    for ok in [
        "AGENTS.md",
        ".mcp.json",
        ".claude/settings.json",
        ".claude/skills/x/SKILL.md",
        "docs/AGENTS.md",
        ".cursorrules",
    ] {
        assert!(writable(ok).is_ok(), "{ok}");
    }
    for bad in [
        "src/main.rs",
        "../AGENTS.md",
        ".claude/../x.md",
        ".claude/.env",
        ".claude/token.json",
        ".claude/a.bin",
        ".claude/projects/x.md",
        "/AGENTS.md",
        ".claude//x.md",
    ] {
        assert!(writable(bad).is_err(), "{bad}");
    }
}

#[test]
fn a_picked_folder_is_a_workspace_only_when_it_holds_projects() {
    let space = std::env::temp_dir().join(format!("whystack-picked-{}", std::process::id()));
    for dir in ["work/site/.git", "setup/app/.claude", "repo/.git", "repo/inner/.git", "notes/2026", "empty"] {
        fs::create_dir_all(space.join(dir)).unwrap();
    }
    let holds = |d: &str| holds_projects(&space.join(d));
    assert!(holds("work"));
    assert!(holds("setup"));
    for project in ["repo", "notes", "empty", "work/site"] {
        assert!(!holds(project), "{project}");
    }
    fs::remove_dir_all(&space).unwrap();
}
