use super::git_copy::{Record, is_old};
use super::read_entries::{Kind, entries, shape};
use std::fs;
use std::path::PathBuf;

const SERVER: &str = r#"{"mcpServers":{"s":{"type":"stdio","command":"npx"}}}"#;

fn repo(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("whystack-registry-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    for (path, text) in files {
        fs::create_dir_all(dir.join(path).parent().unwrap()).unwrap();
        fs::write(dir.join(path), text).unwrap();
    }
    fs::canonicalize(dir).unwrap()
}

#[test]
fn reads_a_stack() {
    let market = r#"{"name":"whystack","plugins":[{"name":"r","source":"./roles/r/r"},{"name":"t","source":"./plugins/t"},{"name":"guard","source":"./hooks/guard"}]}"#;
    let dir = repo(
        "stack",
        &[
            (".claude-plugin/marketplace.json", market),
            ("plugins/t/plugin.json", r#"{"name":"t","version":"1.0.0","description":"T"}"#),
            ("plugins/t/mcp.json", SERVER),
            ("hooks/guard/plugin.json", r#"{"name":"guard"}"#),
            ("skills/a/SKILL.md", "---\nname: a\ndescription: A skill\n---\n"),
        ],
    );
    let found: Vec<String> = entries(&dir)
        .into_iter()
        .map(|e| format!("{} {} {}", e.kind.text(), e.name, e.from.unwrap_or_default()).trim_end().to_string())
        .collect();
    assert_eq!(found, ["plugin t", "mcp s t", "plugin guard", "skill a"], "a role plugin is no entry");
    assert!(!shape(&dir).unwrap().marketplace);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn reads_a_marketplace_and_a_skill_repo() {
    let market = r#"{"name":"m","plugins":[{"name":"p","source":"../../x"}]}"#;
    let dir = repo("market", &[(".claude-plugin/marketplace.json", market), ("plugins/local/plugin.json", "{}")]);
    assert!(shape(&dir).unwrap().marketplace);
    assert_eq!(entries(&dir)[0].folder, None, "a source outside the repo has no folder");
    fs::remove_dir_all(dir).unwrap();
    let market = r#"{"name":"m","plugins":[{"name":"p","source":"./plugins/p"},{"name":"q","source":"./plugins/q"},{"name":"r","source":"./plugins/r"}]}"#;
    let dir = repo(
        "logos",
        &[
            (".agents/plugins/marketplace.json", market),
            ("plugins/p/.codex-plugin/plugin.json", r#"{"interface":{"logo":"./assets/logo.png"}}"#),
            ("plugins/q/.codex-plugin/plugin.json", r#"{"interface":{"logo":"../../secret.png"}}"#),
            ("plugins/r/.claude-plugin/plugin.json", r#"{"icon":"./logo.svg"}"#),
        ],
    );
    let icons: Vec<_> = entries(&dir).into_iter().map(|e| e.icon).collect();
    let want = [Some("plugins/p/assets/logo.png".to_string()), None, Some("plugins/r/logo.svg".to_string())];
    assert_eq!(icons, want, "a Codex logo or a Claude icon, and only inside the plugin");
    fs::remove_dir_all(dir).unwrap();
    let dir = repo("skills", &[("skills/b/SKILL.md", "---\nname: b\ndescription: \"Say \\\"b\\\"\"\n---\n")]);
    assert_eq!(entries(&dir)[0].description, "Say \"b\"");
    assert_eq!((entries(&dir)[0].kind, entries(&dir)[0].name.as_str()), (Kind::Skill, "b"));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn reads_skills_where_the_skills_cli_looks() {
    let skill = |name: &str| format!("---\nname: {name}\ndescription: D\n---\n");
    let dir = repo(
        "homes",
        &[
            ("skills/docs/pdf/SKILL.md", &skill("pdf")),
            ("skills/docs/pdf/inner/SKILL.md", &skill("inner")),
            (".claude/skills/review/SKILL.md", &skill("review")),
            ("examples/demo/SKILL.md", &skill("demo")),
        ],
    );
    let names: Vec<(String, Option<String>)> = entries(&dir).into_iter().map(|e| (e.name, e.folder)).collect();
    assert_eq!(
        names,
        [("pdf".into(), Some("skills/docs/pdf".into())), ("review".into(), Some(".claude/skills/review".into()))],
        "a shallower SKILL.md hides nested ones, and other folders wait for the fallback"
    );
    fs::remove_dir_all(dir).unwrap();
    let dir = repo("root", &[("SKILL.md", &skill("solo")), ("README.md", "x")]);
    assert_eq!(
        entries(&dir).iter().map(|e| (e.name.as_str(), e.folder.as_deref())).collect::<Vec<_>>(),
        [("solo", Some(""))]
    );
    assert!(!shape(&dir).unwrap().marketplace);
    fs::remove_dir_all(dir).unwrap();
    let dir = repo("loose", &[("tools/x/SKILL.md", &skill("x"))]);
    assert_eq!(entries(&dir)[0].folder.as_deref(), Some("tools/x"), "with no usual folder, whystack looks everywhere");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn reads_nothing_through_a_link() {
    let dir = repo("link", &[("out/b/SKILL.md", "---\nname: b\ndescription: B\n---\n"), ("in/README.md", "x")]);
    std::os::unix::fs::symlink(dir.join("out"), dir.join("in/skills")).unwrap();
    assert!(entries(&dir.join("in")).is_empty());
    assert!(shape(&dir.join("in")).is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn tries_a_refresh_once_a_day_even_after_a_failure() {
    let day = 24 * 60 * 60;
    let record = |at, tried| Record { at, tried, ..Record::default() };
    assert!(is_old(&record(None, None), day));
    assert!(!is_old(&record(Some(day), Some(day)), day + 60));
    assert!(is_old(&record(Some(0), Some(0)), day + 60));
    assert!(!is_old(&record(Some(0), Some(day)), 2 * day));
    assert!(is_old(&record(Some(0), Some(day)), 2 * day + 60));
}

use super::adapters::marketplaces::MARKETPLACES;
use super::{BUILT_IN, cache_dir, item_undo_json, item_update_json, list_json, pick_json, update};
use serde_json::{Value, json};
use std::path::Path;
use std::process::Command;
use whystack_stack::registry::lock;

fn isolated(test: &str) -> bool {
    if std::env::current_dir()
        .unwrap()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .starts_with(&format!("whystack-registry-{test}-"))
        && Path::new("shop/.git").exists()
    {
        whystack_stack::find_stack::set_root(Path::new("stack"));
        return false;
    }
    let home = repo(test, &[("stack/roles/.keep", ""), ("stack/skills/.keep", "")]);
    for file in MARKETPLACES {
        let file = home.join("stack").join(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, r#"{"plugins":[]}"#).unwrap();
    }
    for dir in ["shop", "outside"] {
        assert!(
            Command::new("git")
                .args(["init", "--quiet", "-b", "main", dir])
                .current_dir(&home)
                .status()
                .unwrap()
                .success()
        );
    }
    let out = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", &format!("registries::tests::{test}"), "--nocapture"])
        .current_dir(&home)
        .env("HOME", &home)
        .env("WHYSTACK_HOME", &home)
        .env("WHYSTACK_DEFAULT_STACK", format!("file://{}/shop", home.display()))
        .output()
        .unwrap();
    fs::remove_dir_all(home).unwrap();
    assert!(out.status.success(), "{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(String::from_utf8_lossy(&out.stdout).contains("1 passed"));
    true
}

fn git(dir: &str, args: &[&str]) -> String {
    let out = Command::new("git").current_dir(dir).args(args).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

fn revision(dir: &str, files: &[(&str, &str)]) -> String {
    for (path, text) in files {
        let file = Path::new(dir).join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
    git(dir, &["config", "uploadpack.allowFilter", "true"]);
    git(dir, &["add", "-A"]);
    git(dir, &["-c", "user.name=test", "-c", "user.email=abc@example.com", "commit", "-qm", "fixture"]);
    git(dir, &["rev-parse", "HEAD"])
}

fn shop(plugins: Value, files: &[(&str, &str)]) -> String {
    let market = json!({"name":"whystack","plugins":plugins}).to_string();
    let mut data = files.to_vec();
    data.push((MARKETPLACES[0], &market));
    let commit = revision("shop", &data);
    update(BUILT_IN).unwrap();
    commit
}

fn install(name: &str, replace: bool) -> Value {
    let body = json!({"registry":BUILT_IN,"kind":"plugin","name":name,"replace":replace});
    serde_json::from_str(&pick_json(&body.to_string()).unwrap()).unwrap()
}

fn rows() -> lock::Rows {
    lock::read(Path::new("stack")).unwrap()
}

#[test]
fn local_update_and_undo() {
    if isolated("local_update_and_undo") {
        return;
    }
    let first = shop(
        json!([{"name":"demo","source":{"source":"local","path":"./extras/p"}}]),
        &[("extras/p/data", "old"), ("unused/data", "x")],
    );
    let cache = cache_dir().unwrap().join(BUILT_IN);
    assert!(!cache.join("extras/p/data").exists());
    assert_eq!(install("demo", false)["ok"], true);
    assert!(!cache.join("unused/data").exists());
    assert_eq!(rows()["plugins/demo"].commit, first);
    for file in MARKETPLACES {
        let market = super::read_entries::json_in(Path::new("stack"), file);
        assert_eq!(super::read_entries::source_folder(&market["plugins"][0]).unwrap(), "plugins/demo");
    }
    let second = revision("shop", &[("extras/p/data", "new")]);
    update(BUILT_IN).unwrap();
    let list: Value = serde_json::from_str(&list_json().unwrap()).unwrap();
    assert_eq!(list["updates"][0]["commit"], second);
    let body = r#"{"kind":"plugins","name":"demo"}"#;
    item_update_json(body).unwrap();
    assert_eq!(rows()["plugins/demo"].commit, second);
    assert_eq!(fs::read_to_string("stack/plugins/demo/data").unwrap(), "new");
    assert_eq!(fs::read_to_string("state/backup/plugins/demo/files/data").unwrap(), "old");
    item_undo_json(body).unwrap();
    assert_eq!(rows()["plugins/demo"].commit, first);
    assert_eq!(fs::read_to_string("stack/plugins/demo/data").unwrap(), "old");
    assert!(!Path::new("state/backup/plugins/demo").exists());
}

#[test]
fn external_sources() {
    if isolated("external_sources") {
        return;
    }
    let pinned = revision("outside", &[("item/data", "first"), ("other", "root")]);
    let head = revision("outside", &[("item/data", "second")]);
    let url = format!("file://{}/outside", std::env::current_dir().unwrap().display());
    shop(
        json!([
            {"name":"whole","source":{"source":"url","url":url}},
            {"name":"part","source":{"source":"git-subdir","url":url,"path":"item","sha":pinned,"ref":"main"}},
            {"name":"bad","source":{"source":"command"}}
        ]),
        &[],
    );
    install("whole", false);
    install("part", false);
    assert_eq!(rows()["plugins/whole"].commit, head);
    assert_eq!(rows()["plugins/part"].commit, pinned);
    assert_eq!(fs::read_to_string("stack/plugins/whole/item/data").unwrap(), "second");
    assert_eq!(fs::read_to_string("stack/plugins/part/data").unwrap(), "first");
    assert!(!Path::new("stack/plugins/part/other").exists());
    let later = revision("outside", &[("item/data", "third")]);
    let list: Value = serde_json::from_str(&list_json().unwrap()).unwrap();
    assert_eq!(list["updates"], json!([]));
    super::item_update("plugins", "whole").unwrap();
    assert_eq!(rows()["plugins/whole"].commit, later);
    let bad = super::copy_entry::install(BUILT_IN, "plugin", "bad", false, None);
    assert_eq!(bad.unwrap_err(), "whystack cannot install this source type yet");
}

#[test]
fn replace_and_restore_own_hook() {
    if isolated("replace_and_restore_own_hook") {
        return;
    }
    shop(json!([{"name":"demo","source":"./p"}]), &[("p/data", "shop")]);
    fs::create_dir_all("stack/hooks/demo").unwrap();
    fs::write("stack/hooks/demo/data", "mine").unwrap();
    assert!(item_update_json(r#"{"kind":"hooks","name":"demo"}"#).is_err());
    let answer = install("demo", false);
    assert_eq!(answer["ok"], false);
    assert_eq!(answer["clash"]["installed"]["kind"], "hooks");
    assert!(answer["clash"]["installed"]["shop"].is_null());
    assert_eq!(answer["clash"]["incoming"]["shop"], BUILT_IN);
    assert!(rows().is_empty());
    assert_eq!(install("demo", true)["ok"], true);
    assert_eq!(rows()["plugins/demo"].shop, BUILT_IN);
    super::item_undo("plugins", "demo").unwrap();
    assert!(rows().is_empty());
    assert_eq!(fs::read_to_string("stack/hooks/demo/data").unwrap(), "mine");
    assert!(!Path::new("stack/plugins/demo").exists());
}

#[test]
fn refreshes_skills_and_keeps_only_the_last_backup() {
    if isolated("refreshes_skills_and_keeps_only_the_last_backup") {
        return;
    }
    shop(json!([]), &[("skills/a/SKILL.md", "first"), ("skills/a/refs/data", "extra")]);
    fs::create_dir_all("stack/roles/r/r").unwrap();
    fs::write("stack/roles/r/r/r.toml", "skills = ['a']").unwrap();
    fs::create_dir_all("stack/mods/a").unwrap();
    super::copy_entry::install(BUILT_IN, "skill", "a", false, None).unwrap();
    let skill = "stack/roles/r/r/skills/a/SKILL.md";
    assert_eq!(fs::read_to_string(skill).unwrap(), "first");
    assert_eq!(fs::read_to_string("stack/roles/r/r/skills/a/refs/data").unwrap(), "extra");
    for text in ["second", "third"] {
        revision("shop", &[("skills/a/SKILL.md", text)]);
        super::item_update("skills", "a").unwrap();
        assert_eq!(fs::read_to_string(skill).unwrap(), text);
    }
    super::item_undo("skills", "a").unwrap();
    assert_eq!(fs::read_to_string(skill).unwrap(), "second");
    assert!(super::item_undo("skills", "a").is_err());
}

#[test]
fn failed_refresh_restores_files_marketplaces_and_pin() {
    if isolated("failed_refresh_restores_files_marketplaces_and_pin") {
        return;
    }
    let pin = shop(json!([{"name":"demo","source":"./p"}]), &[("p/data", "old")]);
    install("demo", false);
    let markets = || MARKETPLACES.map(|file| fs::read(Path::new("stack").join(file)).unwrap());
    let original = markets();
    fs::create_dir_all("stack/roles/r/r").unwrap();
    fs::write("stack/roles/r/r/r.toml", "skills = ['missing']").unwrap();
    revision("shop", &[("p/data", "new")]);
    assert!(super::item_update("plugins", "demo").unwrap_err().contains("missing"));
    assert_eq!(rows()["plugins/demo"].commit, pin);
    assert_eq!(fs::read_to_string("stack/plugins/demo/data").unwrap(), "old");
    assert_eq!(original, markets());
}

#[test]
fn keeps_duplicate_names_and_reports_a_changed_pin() {
    if isolated("keeps_duplicate_names_and_reports_a_changed_pin") {
        return;
    }
    let old = revision("outside", &[("data", "first")]);
    let new = revision("outside", &[("data", "second")]);
    let url = format!("file://{}/outside", std::env::current_dir().unwrap().display());
    let plugins = |sha: &str| json!([{"name":"same","source":{"source":"url","url":url,"sha":sha}}]);
    shop(plugins(&old), &[]);
    install("same", false);
    shop(plugins(&new), &[]);
    let own = super::find(BUILT_IN).unwrap();
    let other = super::built_in().remove(1);
    super::git_copy::stage(&own.url, None).unwrap().keep(&other).unwrap();
    let list: Value = serde_json::from_str(&list_json().unwrap()).unwrap();
    let shops = list["registries"].as_array().unwrap();
    assert_eq!(shops.len(), 3);
    for shop in &shops[..2] {
        assert_eq!(shop["entries"][0]["name"], "same");
    }
    assert_eq!(list["updates"][0]["commit"], new);
    super::item_update("plugin", "same").unwrap();
    assert_eq!(rows()["plugins/same"].commit, new);
}

#[test]
fn ignores_unrelated_shop_changes() {
    if isolated("ignores_unrelated_shop_changes") {
        return;
    }
    shop(json!([{"name":"demo","source":"./extras/p"}]), &[("extras/p/data", "first")]);
    install("demo", false);
    assert_eq!(rows()["plugins/demo"].tree, git("shop", &["rev-parse", "HEAD:extras/p"]));
    let next = revision("shop", &[("elsewhere/data", "new")]);
    update(BUILT_IN).unwrap();
    let updates = || serde_json::from_str::<Value>(&list_json().unwrap()).unwrap()["updates"].clone();
    assert_eq!(updates(), json!([]));
    let file = "stack/whystack.lock";
    let old = fs::read_to_string(file).unwrap();
    fs::write(file, old.lines().filter(|line| !line.trim().starts_with("tree")).collect::<Vec<_>>().join("\n"))
        .unwrap();
    assert_eq!(updates()[0]["commit"], next);
}

#[test]
fn checks_installed_plugins_and_mods() {
    if isolated("checks_installed_plugins_and_mods") {
        return;
    }
    shop(
        json!([{"name":"demo","source":"./extras/p"},{"name":"theme","source":"./mods/theme"}]),
        &[
            ("extras/p/.codex-plugin/plugin.json", r#"{"name":"demo"}"#),
            ("extras/p/skills/edit/SKILL.md", "---\nname: demo-edit\ndescription: d\n---\n"),
            ("mods/theme/.claude-plugin/plugin.json", r#"{"name":"theme"}"#),
        ],
    );
    install("demo", false);
    install("theme", false);
    fs::create_dir_all("stack/agents").unwrap();
    fs::write("stack/agents/stack.toml", "").unwrap();
    let stack = whystack_stack::Stack::load(Path::new("stack")).unwrap();
    assert_eq!(stack.check(), Vec::<String>::new());
    lock::drop(&stack.root, "plugins", "demo").unwrap();
    let lines = stack.check();
    assert!(lines.iter().any(|line| line.contains("the plugin has no mcp.json")));
    assert!(lines.iter().any(|line| line.contains("must match the folder name")));
}
