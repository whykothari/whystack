use super::{agent_setup, facts, setup_files, show_file};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

const AGENTS: [&str; 3] = ["claude", "codex", "vscode"];

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("whystack-device-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn put(home: &Path, path: &str, text: &str) {
    let file = home.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

fn named<'a>(rows: &'a [Value], name: &str) -> &'a Value {
    rows.iter().find(|row| row["name"] == name).unwrap()
}

#[test]
fn reads_size_and_free_space_from_df() {
    let text = "Filesystem 1024-blocks Used Available Capacity Mounted on\n/dev/disk1 1000 700 300 70% /\n";
    assert_eq!(facts::disk(text), Some((1000 * 1024, 300 * 1024)));
    assert_eq!(facts::disk("no table"), None);
}

#[test]
fn lists_user_plugins_with_their_state() {
    let home = temp("plugins");
    let user = json!([{ "scope": "user" }]);
    let installed =
        json!({ "plugins": { "pen@shop": user, "ink@other": user, "mine@shop": [{ "scope": "project" }] } });
    put(&home, ".claude/plugins/installed_plugins.json", &installed.to_string());
    put(&home, ".claude/settings.json", r#"{"enabledPlugins":{"pen@shop":false}}"#);
    put(
        &home,
        ".codex/config.toml",
        "[plugins.\"pen@shop\"]\nenabled = true\n[plugins.\"gone@shop\"]\nenabled = true\n",
    );
    put(&home, ".codex/plugins/cache/shop/pen/1/plugin.json", "{}");
    put(&home, "stack/.claude-plugin/marketplace.json", r#"{"name":"shop","plugins":[]}"#);
    let found = agent_setup::plugins(&AGENTS, &home, Some(&home.join("stack")));
    assert_eq!(found.rows.len(), 2);
    let pen = named(&found.rows, "pen");
    assert_eq!(pen["agents"], json!({ "claude": "off", "codex": "on" }));
    assert_eq!(pen["inStack"], true);
    assert_eq!(named(&found.rows, "ink")["inStack"], false);
    assert_eq!(found.count("claude"), json!(1));
    assert_eq!(found.count("codex"), json!(1));
    assert_eq!(found.count("vscode"), Value::Null);
    fs::remove_dir_all(&home).unwrap();
}

#[test]
fn joins_one_skill_that_two_agents_share() {
    let home = temp("skills");
    let text = "---\nname: tdd\ndescription: \"Test \\\"first\\\".\"\n---\n";
    put(&home, "stack/skills/tdd/SKILL.md", text);
    for dir in [".claude/skills", ".agents/skills"] {
        fs::create_dir_all(home.join(dir)).unwrap();
        std::os::unix::fs::symlink(home.join("stack/skills/tdd"), home.join(dir).join("tdd")).unwrap();
    }
    put(&home, ".claude/skills/synced/account/pdf/SKILL.md", text);
    put(&home, ".codex/skills/.system/maker/SKILL.md", text);
    put(&home, ".claude/skills/empty/notes.md", "no skill");
    put(&home, ".claude/settings.json", r#"{"skillOverrides":{"pdf":"off"}}"#);
    let found = agent_setup::skills(&["claude", "codex"], &home, Some(&home.join("stack")));
    let tdd = named(&found.rows, "tdd");
    assert_eq!(tdd["agents"], json!({ "claude": "on", "codex": "on" }));
    assert_eq!((&tdd["source"], &tdd["description"]), (&json!("stack"), &json!("Test \"first\".")));
    assert_eq!(named(&found.rows, "pdf")["source"], "account");
    assert_eq!(named(&found.rows, "maker")["source"], "built-in");
    assert_eq!(found.rows.len(), 3);
    assert_eq!((found.count("claude"), found.count("codex")), (json!(1), json!(2)));
    fs::remove_dir_all(&home).unwrap();
}

#[test]
fn shows_a_listed_file_and_hides_its_secrets() {
    let home = temp("files");
    put(&home, "notes/rules.md", "# Rules\n");
    fs::create_dir_all(home.join(".claude")).unwrap();
    std::os::unix::fs::symlink(home.join("notes/rules.md"), home.join(".claude/CLAUDE.md")).unwrap();
    let settings = json!({ "model": "opus", "env": { "PLACE": "hidden-1" }, "apiKeyHelper": "run me", "my_token": 5 });
    put(&home, ".claude/settings.json", &settings.to_string());
    let config = "model = \"x\"\n[mcp_servers.a]\nurl = \"https://me:hidden-2@example.com/mcp?k=hidden-3\"\nargs = [\"hidden-4\"]\nbearer_token = \"hidden-5\"\n";
    put(&home, ".codex/config.toml", config);
    put(&home, ".codex/hooks.json", "not json hidden-6");
    put(&home, ".codex/auth.json", "{}");
    let files = agent_setup::files(&AGENTS, &home);
    assert_eq!(files.len(), 4);
    let read = |path: &str| show_file::read(&home, &files, path);

    let rules = read("~/.claude/CLAUDE.md").unwrap();
    assert_eq!(rules["text"], "# Rules\n");
    assert!(rules["link"].is_string());

    let shown = read("~/.claude/settings.json").unwrap();
    assert_eq!(shown["masked"], true);
    let shown: Value = serde_json::from_str(shown["text"].as_str().unwrap()).unwrap();
    assert_eq!(shown["model"], "opus");
    assert_eq!((&shown["env"]["PLACE"], &shown["my_token"]), (&json!("•••"), &json!("•••")));

    let codex = read("~/.codex/config.toml").unwrap();
    let text = codex["text"].as_str().unwrap();
    assert!(text.contains("https://example.com/mcp\"") && !text.contains("hidden"));

    let broken = read("~/.codex/hooks.json").unwrap();
    assert!(broken["text"].is_null() && broken["note"].is_string());

    assert!(read("~/.codex/auth.json").is_err());
    assert!(read("~/.claude/../.codex/auth.json").is_err());
    fs::remove_dir_all(&home).unwrap();
}

#[test]
fn hides_only_the_keys_that_hold_a_secret() {
    let shown = |text: &str| show_file::masked_text("a.json", text).unwrap();
    let plain = r#"{"author":{"name":"Ana"},"authors":["Ana"],"max_tokens":100}"#;
    assert_eq!(shown(plain), (plain.to_string(), false));
    for key in ["auth", "oauth", "Authorization", "bearer_token", "x-auth", "tokens", "clientSecret"] {
        let (text, masked) = shown(&json!({ key: "hidden" }).to_string());
        assert!(masked && !text.contains("hidden"), "{key}");
    }
}

#[test]
fn keeps_a_link_out_of_the_home_folder_closed() {
    let (home, outside) = (temp("inside"), temp("outside"));
    put(&outside, "rules.md", "private");
    fs::create_dir_all(home.join(".claude")).unwrap();
    std::os::unix::fs::symlink(outside.join("rules.md"), home.join(".claude/CLAUDE.md")).unwrap();
    let files = agent_setup::files(&AGENTS, &home);
    assert!(show_file::read(&home, &files, "~/.claude/CLAUDE.md").unwrap()["text"].is_null());
    fs::remove_dir_all(&home).unwrap();
    fs::remove_dir_all(&outside).unwrap();
}

#[test]
fn reads_and_finds_a_skill_of_the_computer() {
    let home = temp("own").canonicalize().unwrap();
    put(&home, ".agents/skills/note/SKILL.md", "---\nname: note\ndescription: Four.\n---\n12345678");
    put(&home, ".agents/skills/note/refs/a.md", "a");
    put(&home, ".codex/skills/.system/maker/SKILL.md", "x");
    fs::create_dir_all(home.join(".claude/skills")).unwrap();
    std::os::unix::fs::symlink(home.join(".agents/skills/note"), home.join(".claude/skills/note")).unwrap();
    let rows = agent_setup::skills(&AGENTS, &home, None).rows;
    let note = named(&rows, "note");
    assert_eq!((&note["active"], &note["lazy"]), (&json!(3), &json!(2)));
    put(&home, ".codex/skills/note/SKILL.md", "another skill");
    let places = agent_setup::places_of(&AGENTS, &home, &home.join(".agents/skills/note"));
    assert_eq!(places, [home.join(".agents/skills/note"), home.join(".claude/skills/note")]);
    fs::remove_dir_all(&home).unwrap();
}

#[test]
fn lists_each_setup_file_once_and_no_secret() {
    let home = temp("setup-files");
    put(&home, "stack/skills/note/SKILL.md", "note");
    put(&home, "stack/skills/note/api-token.txt", "x");
    put(&home, "stack/.git/HEAD", "x");
    put(&home, ".agents/styles/plain.md", "plain");
    put(&home, ".claude/CLAUDE.md", "rules");
    put(&home, ".claude/commands/go.md", "go");
    put(&home, ".claude/history.jsonl", "x");
    fs::create_dir_all(home.join(".claude/skills")).unwrap();
    std::os::unix::fs::symlink(home.join("stack/skills/note"), home.join(".claude/skills/note")).unwrap();
    let found = setup_files::all(&AGENTS, &home, Some(&home.join("stack")));
    let paths: Vec<_> = found.iter().map(|f| f["path"].as_str().unwrap()).collect();
    assert_eq!(
        paths,
        [
            "~/.claude/CLAUDE.md",
            "~/stack/skills/note/SKILL.md",
            "~/.agents/styles/plain.md",
            "~/.claude/commands/go.md"
        ]
    );
    put(&home, "stack/run.sh", "echo hi");
    let found = setup_files::all(&AGENTS, &home, Some(&home.join("stack")));
    assert_eq!(show_file::read(&home, &found, "~/stack/run.sh").unwrap()["editable"], true);
    fs::remove_dir_all(&home).unwrap();
}
