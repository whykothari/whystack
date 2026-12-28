use super::*;

fn page<'a>(home: &'a Path, stack: Option<&'a Path>) -> Page<'a> {
    Page::new(home, stack, vec!["claude".into(), "codex".into(), "other".into()], Errors::default())
}

fn fixture(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hook-page-{name}-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    dir.canonicalize().unwrap()
}

fn put(dir: &Path, name: &str, text: &str) {
    let file = dir.join(name);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

#[test]
fn linked_blocks_stay_in_stack_and_other_commands_merge() {
    let dir = fixture("merge");
    put(
        &dir,
        "agents/stack.toml",
        r#"[[claude.hooks.Stop]]
hooks = [{type="command", command="echo hello"}]"#,
    );
    put(
        &dir,
        ".claude/settings.json",
        r#"{"hooks":{"Stop":[{"hooks":[{"command":"echo hello"},{"command":"date"}]}]}}"#,
    );
    put(&dir, ".codex/hooks.json", r#"{"hooks":{"Stop":[{"hooks":[{"command":"date"}]}]}}"#);
    let mut p = page(&dir, Some(&dir));
    p.scan(&[]);
    let doc = p.finish();
    let hooks = doc["hooks"].as_array().unwrap();
    assert_eq!(hooks.len(), 2);
    let block = hooks.iter().find(|v| v["kind"] == "block").unwrap();
    assert_eq!(block["agents"]["claude"], "runs");
    let outside = hooks.iter().find(|v| v["source"] == "outside").unwrap();
    assert_eq!(outside["agents"], json!({"claude":"runs","codex":"not trusted","other":"not supported"}));
    assert_ne!(block["id"], outside["id"]);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn script_names_and_fallback() {
    assert_eq!(checks::name("python3 ~/bin/guard.py --check"), "guard.py");
    assert_eq!(checks::name("bash '${CLAUDE_PLUGIN_ROOT}/a b.sh'"), "a b.sh");
    assert_eq!(checks::name("echo hello"), "echo");
    assert_eq!(checks::name("/bin/sh -c 'rex start --agent claude 2>/dev/null || true'"), "rex");
    assert_eq!(checks::name("bash -c \"~/bin/notes.sh\""), "notes.sh");
}

#[test]
fn script_paths_and_project_identity() {
    let dir = fixture("paths");
    let project = dir.join("project");
    put(&project, "test.py", "");
    put(&dir, "bin/go.sh", "");
    put(&dir, "hooks/demo/run.js", "");
    put(
        &dir,
        "hooks/demo/hooks/hooks.json",
        r#"{"hooks":{"Stop":[{"hooks":[{"command":"node ${CLAUDE_PLUGIN_ROOT}/run.js"}]}]}}"#,
    );
    let doc =
        r#"{"hooks":{"Stop":[{"matcher":"[","hooks":[{"command":"python test.py"},{"command":"~/bin/go.sh"}]}]}}"#;
    put(&project, ".claude/settings.json", doc);
    put(&project, ".codex/hooks.json", doc);
    put(&project, ".claude/settings.local.json", "{");
    let mut p = page(&dir, Some(&dir));
    p.scan(&[project]);
    let doc = p.finish();
    assert_eq!(doc["errors"].as_array().unwrap().len(), 1);
    assert_eq!(doc["hooks"].as_array().unwrap().len(), 3);
    for item in doc["hooks"].as_array().unwrap() {
        assert!(item["scripts"][0]["text"].is_string(), "{item}");
        let checks = item["problems"].as_array().unwrap();
        assert!(checks.iter().any(|v| v["check"] == "script" && v["ok"] == true));
        if item["source"] == "project" {
            assert!(checks.iter().any(|v| v["check"] == "matcher" && v["ok"] == false));
        } else {
            assert_eq!(item["plugin"], "demo@whystack");
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

const HASH: &str = "sha256:b17846e5b9fcf932448a537996b5e9e212cf40709442d6d0d9d562ed19e040be";

#[test]
fn codex_hash_uses_normalized_single_handler() {
    assert_eq!(
        trust::trusted_hash("stop", Some("ignored"), &json!({"command":"echo hello","type":"command"})).unwrap(),
        HASH
    );
}

#[test]
fn codex_config_distinguishes_disabled_changed_and_absent() {
    let mut entry =
        Entry { data: json!({"event":"PreToolUse","matcher":"Edit","raw":{"command":"run"}}), group: 2, index: 1 };
    let prefix = "/demo/hooks.json";
    let key = "/demo/hooks.json:pre_tool_use:2:1";
    let mut config = json!({});
    assert_eq!(trust::state(&config, prefix, &entry, None), "not trusted");
    config["hooks"]["state"][key] =
        json!({"trusted_hash":trust::trusted_hash("pre_tool_use",Some("Edit"),&entry.data["raw"])});
    assert_eq!(trust::state(&config, prefix, &entry, None), "runs");
    entry.data["raw"]["command"] = json!("changed");
    assert_eq!(trust::state(&config, prefix, &entry, None), "not trusted");
    config["hooks"]["state"][key]["enabled"] = json!(false);
    assert_eq!(trust::state(&config, prefix, &entry, None), "off");
}

#[test]
fn installed_plugin_checks_both_hashes() {
    let dir = fixture("bundle");
    let plugin = dir.join(".codex/plugins/cache/sample/demo/1");
    put(&plugin, "hooks/hooks.json", r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"echo hello"}]}]}}"#);
    let bundle = trust::fingerprint(&plugin).unwrap();
    put(
        &dir,
        ".codex/config.toml",
        &format!(
            r#"[plugins."demo@sample"]
enabled = true
[hooks.state."demo@sample:hooks/hooks.json:stop:0:0"]
trusted_hash = "{HASH}"
trusted_content_hash = "{bundle}""#
        ),
    );
    for expected in ["runs", "not trusted"] {
        let mut p = page(&dir, None);
        p.scan(&[]);
        assert_eq!(p.finish()["hooks"][0]["agents"]["codex"], expected);
        if expected == "runs" {
            put(&plugin, "script.sh", "echo changed");
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn codex_root_manifest_needs_a_hooks_path() {
    let dir = fixture("agent-plugin");
    let plugin = dir.join(".codex/plugins/cache/sample/demo/1");
    put(&plugin, "hooks/hooks.json", r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"echo hello"}]}]}}"#);
    put(&dir, ".codex/config.toml", "[plugins.\"demo@sample\"]\nenabled = true");
    let codex = |dir: &Path| {
        let mut p = page(dir, None);
        p.scan(&[]);
        p.finish()["hooks"][0]["agents"]["codex"].clone()
    };
    let mut manifest =
        json!({"$schema":whystack_stack::plugins::PLUGIN_SCHEMA,"name":"demo","hooks":"./hooks/hooks.json"});
    put(&plugin, "plugin.json", &manifest.to_string());
    assert!(codex(&dir).is_null());
    manifest["extensions"] = json!({"com.openai":{"hooks":"./hooks/hooks.json"}});
    put(&plugin, "plugin.json", &manifest.to_string());
    assert_eq!(codex(&dir), "not trusted");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn manifest_and_default_file_share_one_plugin() {
    let dir = fixture("manifest");
    put(
        &dir,
        "plugins/sample/plugin.json",
        r#"{"name":"tools","hooks":{"Stop":[{"hooks":[{"command":"echo done"}]}]}}"#,
    );
    put(
        &dir,
        "plugins/sample/hooks/hooks.json",
        r#"{"hooks":{"PreToolUse":[{"matcher":"Bash|Edit","hooks":[{"command":"check"}]}]}}"#,
    );
    put(&dir, ".claude/settings.json", r#"{"disableAllHooks":true,"enabledPlugins":{"tools@whystack":false}}"#);
    let mut p = page(&dir, Some(&dir));
    p.scan(&[]);
    let doc = p.finish();
    assert_eq!(doc["hooks"].as_array().unwrap().len(), 1);
    let item = &doc["hooks"][0];
    assert_eq!(item["source"], "plugin");
    assert_eq!(item["agents"]["claude"], "off");
    assert_eq!(item["entries"].as_array().unwrap().len(), 2);
    assert!(item["problems"].as_array().unwrap().iter().any(|v| v["check"] == "disableAllHooks" && v["ok"] == false));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_hook_name_shows_no_secret() {
    let dir = fixture("names");
    let hooks = r#"{"hooks":{"Stop":[{"hooks":[{"command":"DB_PASSWORD=hunter2 true"},{"type":"http","url":"https://me:pass@example.com?token=x"},{"type":"http","url":"example.com/hook?token=y"}]}]}}"#;
    put(&dir, ".claude/settings.json", hooks);
    let mut names = import::names(&dir, &["claude".into()], |text| text.contains("hunter2"));
    names.sort();
    assert_eq!(names, ["URL", "a hook in ~/.claude/settings.json", "example.com"]);
    fs::remove_dir_all(dir).unwrap();
}

mod agents_files;
mod writes;
