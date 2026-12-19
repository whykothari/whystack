use super::*;

fn git(dir: &Path, args: &[&str]) {
    let ok = run_program::run(
        Spec::new("git").args(["-c", "user.name=t", "-c", "user.email=t@example.com"]).arg("-C").arg(dir).args(args),
    )
    .unwrap()
    .ok;
    assert!(ok, "git {args:?}");
}

#[test]
fn main_clone_finds_the_clone_of_a_worktree() {
    let dir = std::env::temp_dir().join(format!("whystack-wt-{}", std::process::id()));
    fs::create_dir_all(dir.join("main")).unwrap();
    let dir = fs::canonicalize(&dir).unwrap();
    let (main, tree) = (dir.join("main"), dir.join("tree"));
    git(&main, &["init", "-q"]);
    git(&main, &["commit", "-q", "--allow-empty", "-m", "first"]);
    git(&main, &["worktree", "add", "-q", "../tree"]);

    assert_eq!(main_clone(&tree), Some(main.clone()));
    assert_eq!(main_clone(&main), None);
    assert_eq!(main_clone(&dir), None);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn main_clone_finds_the_checkout_of_a_submodule_worktree() {
    let dir = std::env::temp_dir().join(format!("whystack-sub-{}", std::process::id()));
    fs::create_dir_all(dir.join("lib")).unwrap();
    fs::create_dir_all(dir.join("top")).unwrap();
    let dir = fs::canonicalize(&dir).unwrap();
    git(&dir.join("lib"), &["init", "-q"]);
    git(&dir.join("lib"), &["commit", "-q", "--allow-empty", "-m", "first"]);
    let top = dir.join("top");
    git(&top, &["init", "-q"]);
    git(&top, &["-c", "protocol.file.allow=always", "submodule", "add", "-q", "../lib", "lib"]);
    git(&top.join("lib"), &["worktree", "add", "-q", "../../tree"]);

    assert_eq!(main_clone(&dir.join("tree")), Some(top.join("lib")));
    assert_eq!(main_clone(&top.join("lib")), None);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn main_clone_skips_a_separate_git_dir_with_no_checkout_on_record() {
    let dir = std::env::temp_dir().join(format!("whystack-sep-{}", std::process::id()));
    fs::create_dir_all(dir.join("main")).unwrap();
    let dir = fs::canonicalize(&dir).unwrap();
    let main = dir.join("main");
    git(&main, &["init", "-q", "--separate-git-dir", "../store"]);
    git(&main, &["commit", "-q", "--allow-empty", "-m", "first"]);
    git(&main, &["worktree", "add", "-q", "../tree"]);

    assert_eq!(main_clone(&dir.join("tree")), None);
    assert_eq!(main_clone(&main), None);
    git(&main, &["config", "core.worktree", &main.display().to_string()]);
    assert_eq!(main_clone(&dir.join("tree")), Some(main.clone()));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn knows_the_commands_that_write() {
    assert!(WRITERS.contains(&"deps") && WRITERS.contains(&"mode"));
    assert!(!WRITERS.contains(&"check") && !WRITERS.contains(&"status"));
}

#[test]
fn keeps_the_newest_time_of_each_file() {
    let times = parse_times("@200\n\nroles/a/SKILL.md\n@100\n\nroles/a/SKILL.md\nroles/a/LICENSE\n");
    assert_eq!(times["roles/a/SKILL.md"], 200);
    assert_eq!(times["roles/a/LICENSE"], 100);
}

#[test]
fn shows_only_stack_paths() {
    assert_eq!(to_page("roles/core/core/plugin.json").as_deref(), Some("roles/core/core/plugin.json"));
    assert_eq!(to_page(".claude-plugin/marketplace.json").as_deref(), Some(".claude-plugin/marketplace.json"));
    assert_eq!(to_page("README.md"), None);
}

#[test]
fn reads_each_mode_folder_of_a_role() {
    assert!(wanted("roles/marketing/cmo/cmo.toml"));
    assert!(wanted("roles/marketing/cmo/plugin.json"));
    assert!(wanted("roles/marketing/cmo/skills/logo/SKILL.md"));
    assert!(!wanted("roles/marketing/cmo/other.toml"));
    assert!(!wanted("roles/marketing/config/cmo.toml"));
    assert!(wanted("mods/filetree/hooks/register.tsx"));
    assert!(wanted("mods/filetree/LICENSE"));
    assert!(wanted("plugin-registry/apify/README.md"));
    assert!(!wanted("mods/filetree/media/filetree-ask.gif"));
    assert_eq!(part_of("roles/marketing/cmo/skills/logo/SKILL.md"), "cmo/logo");
    assert_eq!(part_of("roles/marketing/cmo/cmo.toml"), "cmo");
}
