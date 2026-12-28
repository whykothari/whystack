use super::*;
use whystack_stack::{
    plugins::{CLAUDE_MARKETPLACE, CODEX_MARKETPLACE},
    stack_files::{read_json, toml_json},
};
const SAVE: &str = "/api/hooks/save";
const MOVE: &str = "/api/hooks/move";
const OFF: &str = "/api/hooks/off";
const DOC: &str = r#"{"hooks":{"Stop":[{"matcher":"test","hooks":[{"command":"echo hello","type":"command"}]}]}}"#;

fn setup(name: &str) -> (PathBuf, PathBuf) {
    let dir = fixture(name);
    let stack = dir.join("stack");
    for file in [CLAUDE_MARKETPLACE, CODEX_MARKETPLACE] {
        put(&stack, file, r#"{"name":"sample","plugins":[]}"#);
    }
    put(&stack, "agents/stack.toml", "flag = true\n");
    (dir, stack)
}
fn scan<'a>(home: &'a Path, stack: &'a Path) -> Page<'a> {
    let mut p = page(home, Some(stack));
    p.scan(&[home.join("project")]);
    p
}
fn first(page: &Page) -> Value {
    page.items.values().next().unwrap()["id"].clone()
}
fn run(page: &Page, path: &str, body: &Value) -> Result<Value, String> {
    let (changes, more, _) = page.plan(path, body)?;
    let mut out = changes.apply(page.home, page.stack)?;
    out.as_object_mut().unwrap().extend(more);
    Ok(out)
}
fn saved(home: &Path, file: &str) -> bool {
    let trash = fs::read_dir(home.join(".whystack/trash")).unwrap();
    trash.flatten().any(|e| fs::read_to_string(e.path().join(file)).is_ok_and(|v| v == DOC))
}

#[test]
fn create_and_switch() {
    let (home, stack) = setup("save");
    let p = scan(&home, &stack);
    let body = |text: &str| json!({"name":"demo","agents":["claude"],"json":text});
    for text in ["{", "{}", "{\"hooks\":{\"Stop\":[{}]}}"] {
        assert!(run(&p, SAVE, &body(text)).is_err());
    }
    assert!(!stack.join("hooks").exists());
    assert!(run(&p, SAVE, &body(DOC)).unwrap()["next"].is_string());
    assert!(run(&p, SAVE, &body(DOC)).is_err());
    for file in [CLAUDE_MARKETPLACE, CODEX_MARKETPLACE] {
        assert_eq!(read_json(&stack.join(file)).unwrap()["plugins"][0]["name"], "demo");
    }
    let root = stack.join("hooks/demo");
    let manifest = read_json(&root.join("plugin.json")).unwrap();
    assert_eq!(manifest["extensions"]["com.whykothari.whystack"]["plugin-type"], "hook");
    assert_eq!(manifest["extensions"]["com.openai"]["hooks"], "./hooks/hooks.json");
    assert!(read_json(&root.join(".claude-plugin/plugin.json")).unwrap()["extensions"]["com.openai"].is_null());
    let config = || toml_json(&stack.join("agents/stack.toml")).unwrap();
    assert_eq!(config()["claude"]["enabledPlugins"]["demo@sample"], true);
    assert_eq!(config()["codex"]["plugins"]["demo@sample"]["enabled"], false);
    let p = scan(&home, &stack);
    let item = p.items.values().next().unwrap();
    assert_eq!(fs::read_to_string(root.join("hooks/hooks.json")).unwrap(), DOC);
    assert_eq!(item["agents"]["codex"], "not set");
    assert_eq!(item["kind"], "plugin");
    run(&p, OFF, &json!({"id":first(&p),"agents":["claude"],"on":false})).unwrap();
    assert_eq!(config()["claude"]["enabledPlugins"]["demo@sample"], false);
    assert_eq!(config()["flag"], true);
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn move_outside_with_backup() {
    let (home, stack) = setup("outside");
    put(&home, ".claude/settings.json", DOC);
    put(&home, ".codex/hooks.json", DOC);
    put(&stack, "plugins/echo/plugin.json", "{}");
    let p = scan(&home, &stack);
    let out = run(&p, MOVE, &json!({"id":first(&p)})).unwrap();
    assert_eq!(out["name"], "echo-2");
    let cfg = toml_json(&stack.join("agents/stack.toml")).unwrap();
    assert_eq!(cfg["claude"]["enabledPlugins"]["echo-2@sample"], true);
    assert_eq!(cfg["codex"]["plugins"]["echo-2@sample"]["enabled"], true);
    for file in [".claude/settings.json", ".codex/hooks.json"] {
        assert!(read_json(&home.join(file)).unwrap()["hooks"]["Stop"].is_null());
        assert!(saved(&home, file));
    }
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn a_hook_with_no_command_has_a_name() {
    let (home, stack) = setup("names");
    let named = |raw: Value| {
        put(&home, ".claude/settings.json", &json!({"hooks":{"Stop":[{"hooks":[raw]}]}}).to_string());
        scan(&home, &stack).items.values().next().unwrap()["name"].clone()
    };
    assert_eq!(named(json!({"type":"prompt","prompt":"Is the work done?"})), "Prompt");
    assert_eq!(named(json!({"type":"agent","prompt":"Run the tests"})), "Agent");
    assert_eq!(named(json!({"type":"mcp_tool","server":"notes","tool":"add_note"})), "add_note");
    assert_eq!(named(json!({"type":"http","url":"https://hooks.example.com/stop"})), "hooks.example.com");
    assert_eq!(named(json!({"type":"mcp_tool","server":"notes"})), "Tool");
    assert_eq!(named(json!({"type":"http","url":"hooks"})), "URL");
    assert_eq!(named(json!({"command":"python3 ~/bin/guard.py"})), "guard.py");
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn switch_keeps_the_entry_and_puts_it_back() {
    let (home, stack) = setup("switch");
    put(&home, ".claude/settings.json", DOC);
    put(&home, ".codex/hooks.json", DOC);
    let read = |file: &str| read_json(&home.join(file)).unwrap();
    let state = || scan(&home, &stack).finish()["hooks"][0].clone();
    let id = first(&scan(&home, &stack));
    let body = |on: bool| json!({"id":id,"agents":["claude"],"on":on});
    run(&scan(&home, &stack), OFF, &body(false)).unwrap();
    assert!(read(".claude/settings.json")["hooks"]["Stop"].is_null());
    assert_eq!(read(".codex/hooks.json"), serde_json::from_str::<Value>(DOC).unwrap());
    assert_eq!((&state()["id"], &state()["agents"]["claude"]), (&id, &json!("off")));
    run(&scan(&home, &stack), OFF, &body(true)).unwrap();
    assert_eq!(read(".claude/settings.json"), serde_json::from_str::<Value>(DOC).unwrap());
    assert_eq!(fs::read_to_string(home.join(".whystack/hooks-off.toml")).unwrap().trim(), "");
    let p = scan(&home, &stack);
    let (_, _, jobs) = p.plan(OFF, &json!({"id":id,"agents":["codex"],"on":false})).unwrap();
    assert!(matches!(&jobs[..], [live::Live::Entry { key, on: false }] if key.ends_with("hooks.json:stop:0:0")));
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn set_up_writes_only_events_that_the_agent_knows() {
    let (home, stack) = setup("other-agent");
    let hook = |event: &str| json!({"hooks":{event:[{"hooks":[{"type":"command","command":"date"}]}]}}).to_string();
    for (event, works) in [("Notification", false), ("Stop", true)] {
        put(&home, ".claude/settings.json", &hook(event));
        let p = scan(&home, &stack);
        let out = run(&p, OFF, &json!({"id":first(&p),"agents":["codex"],"on":true}));
        assert_eq!(out.is_ok(), works, "{event}");
        assert_eq!(home.join(".codex/hooks.json").exists(), works);
    }
    let item = scan(&home, &stack).finish()["hooks"][0].clone();
    assert_eq!(item["agents"]["codex"], "not trusted");
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn edit_script_and_remove() {
    let (home, stack) = setup("edit");
    put(&home, "bin/go.sh", "exit 0\n");
    put(&home, "other.sh", "exit 0\n");
    let doc = |seconds: u64| json!({"hooks":{"Stop":[{"hooks":[{"type":"command","command":"~/bin/go.sh","timeout":seconds}]}]}});
    put(&home, ".claude/settings.json", &doc(5).to_string());
    let act = |path: &str, mut body: Value| {
        let p = scan(&home, &stack);
        body["id"] = first(&p);
        run(&p, path, &body)
    };
    for text in ["{", r#"{"hooks":{}}"#] {
        assert!(act("/api/hooks/edit", json!({"text":text})).is_err());
    }
    let id = act("/api/hooks/edit", json!({"text":doc(9).to_string()})).unwrap()["id"].clone();
    assert_eq!(first(&scan(&home, &stack)), id);
    assert_eq!(read_json(&home.join(".claude/settings.json")).unwrap(), doc(9));
    let script = |file: &str| act("/api/hooks/script", json!({"path":home.join(file),"text":"exit 1\n"}));
    assert!(script("other.sh").is_err());
    script("bin/go.sh").unwrap();
    assert_eq!(fs::read_to_string(home.join("bin/go.sh")).unwrap(), "exit 1\n");
    assert_eq!(act("/api/hooks/remove", json!({})).unwrap()["gone"], true);
    assert_eq!(scan(&home, &stack).items.len(), 0);
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn the_same_script_in_whystack_shows_as_a_copy() {
    let (home, stack) = setup("twins");
    put(&stack, "hooks/demo/run.sh", "exit 0\n");
    let doc = DOC.replace("echo hello", "bash ${CLAUDE_PLUGIN_ROOT}/run.sh");
    put(&stack, "hooks/demo/hooks/hooks.json", &doc);
    let link = home.join("bin/run.sh");
    fs::create_dir_all(link.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(stack.join("hooks/demo/run.sh"), &link).unwrap();
    put(&home, ".claude/settings.json", &DOC.replace("echo hello", "bash ~/bin/run.sh"));
    let hooks = scan(&home, &stack).finish()["hooks"].clone();
    let of = |source: &str| hooks.as_array().unwrap().iter().find(|h| h["source"] == source).unwrap().clone();
    assert_eq!(of("outside")["copyOf"]["name"], "demo");
    assert_eq!(of("outside")["from"], "Claude Code");
    assert_eq!(of("stack")["copyOf"], Value::Null);
    let own: Vec<_> = of("stack")["related"].as_array().unwrap().iter().map(|f| f["own"].clone()).collect();
    assert!(own.contains(&json!("hooks/demo/run.sh")), "{own:?}");
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn legacy_block_becomes_plugin() {
    let (home, stack) = setup("block");
    let (top, next) =
        ("# My stack.\n[ui]\ntheme = \"auto\" # or dark\n", "# Plugins that I use.\n[claude.enabledPlugins]\n");
    put(&stack, "agents/stack.toml", &format!("{top}\n[[claude.hooks.Stop]]\nhooks = [{{command='date'}}]\n\n{next}"));
    let p = scan(&home, &stack);
    run(&p, MOVE, &json!({"id":first(&p)})).unwrap();
    let text = fs::read_to_string(stack.join("agents/stack.toml")).unwrap();
    assert!(text.starts_with(&format!("{top}\n{next}")), "{text}");
    let config = toml_json(&stack.join("agents/stack.toml")).unwrap();
    assert!(config["claude"]["hooks"]["Stop"].is_null());
    assert_eq!(config["claude"]["enabledPlugins"]["date@sample"], true);
    assert!(stack.join("hooks/date/hooks/hooks.json").exists());
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn moving_one_block_keeps_comments_and_the_other_block() {
    let (home, stack) = setup("two-blocks");
    let top = "# My stack.\n[claude]\nmode = \"auto\" # or plan\n";
    let block = |event: &str, command: &str| {
        format!(
            "\n[[claude.hooks.{event}]]\nmatcher = \"a\"\n\n[[claude.hooks.{event}.hooks]]\ncommand = \"{command}\"\n"
        )
    };
    let next = "\n# Plugins.\n[claude.enabledPlugins]\n";
    let text = format!("{top}{}{}{next}", block("PreToolUse", "date"), block("Stop", "uptime"));
    put(&stack, "agents/stack.toml", &text);
    let p = scan(&home, &stack);
    let id = p.items.values().find(|v| v["name"] == "date").unwrap()["id"].clone();
    run(&p, MOVE, &json!({"id":id})).unwrap();
    let text = fs::read_to_string(stack.join("agents/stack.toml")).unwrap();
    assert!(text.starts_with(top) && text.contains(next), "{text}");
    assert!(text.contains("uptime") && !text.contains("command = \"date\""), "{text}");
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn a_script_that_runs_directly_needs_permission() {
    use std::os::unix::fs::PermissionsExt;
    let (home, stack) = setup("permission");
    put(&home, "bin/go.sh", "exit 0\n");
    let script = home.join("bin/go.sh");
    for (command, mode, wanted) in
        [("~/bin/go.sh", 0o644, 1), ("~/bin/go.sh", 0o755, 0), ("bash ~/bin/go.sh", 0o644, 0)]
    {
        let doc = json!({"hooks":{"Stop":[{"hooks":[{"type":"command","command":command}]}]}});
        put(&home, ".claude/settings.json", &doc.to_string());
        fs::set_permissions(&script, fs::Permissions::from_mode(mode)).unwrap();
        let problems = scan(&home, &stack).finish()["hooks"][0]["problems"].clone();
        let found = problems.as_array().unwrap().iter().filter(|p| p["check"] == "permission").count();
        assert_eq!(found, wanted, "{command} {mode:o}");
    }
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn project_round_trip() {
    let (home, stack) = setup("restore");
    let file = "project/.claude/settings.local.json";
    put(&home, file, DOC);
    put(&home, "project/.whystack/config.toml", "# My project.\nmode = \"demo\"\n");
    let id = first(&scan(&home, &stack));
    for on in [false, true] {
        let p = scan(&home, &stack);
        assert_eq!(first(&p), id);
        run(&p, OFF, &json!({"id":id,"agents":["claude"],"on":on})).unwrap();
        let config = home.join("project/.whystack/config.toml");
        assert!(fs::read_to_string(&config).unwrap().starts_with("# My project.\nmode = \"demo\"\n"));
        let doc = toml_json(&config).unwrap();
        if !on {
            assert_eq!(doc["hooks"]["off"][0]["raw"]["command"], "echo hello");
            assert_eq!(scan(&home, &stack).finish()["hooks"][0]["agents"]["claude"], "off");
        }
    }
    assert_eq!(read_json(&home.join(file)).unwrap(), serde_json::from_str::<Value>(DOC).unwrap());
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn mods_are_not_hooks() {
    let (home, stack) = setup("modules");
    put(&stack, "mods/demo/hooks/hooks.json", r#"{"description":"demo","modules":["one","two"]}"#);
    put(&stack, "mods/both/hooks/hooks.json", DOC);
    put(&home, ".claude/plugins/cache/sample/live/1/hooks/hooks.json", r#"{"modules":["one"]}"#);
    let result = scan(&home, &stack).finish();
    assert_eq!(result["errors"], json!([]));
    assert_eq!(result["hooks"], json!([]));
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn rollback_keeps_concurrent_change() {
    let (home, stack) = setup("rollback");
    let mut plan = changes::Changes::default();
    let first = stack.join("agents/stack.toml");
    let last = stack.join("z.toml");
    *plan.text(&first).unwrap() = "flag = false".into();
    *plan.text(&stack.join("hooks/new/plugin.json")).unwrap() = "{}".into();
    *plan.text(&last).unwrap() = "new = true".into();
    put(&stack, "z.toml", "other = true");
    assert!(plan.apply(&home, Some(&stack)).is_err());
    assert_eq!(fs::read_to_string(first).unwrap(), "flag = true\n");
    assert!(!stack.join("hooks").exists());
    assert_eq!(fs::read_to_string(last).unwrap(), "other = true");
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn plugin_state_uses_all_handlers() {
    let (home, stack) = setup("states");
    put(
        &home,
        ".codex/plugins/cache/sample/demo/1/hooks/hooks.json",
        r#"{"hooks":{"Stop":[{"hooks":[{"command":"date"},{"command":"echo hello"}]}]}}"#,
    );
    let prefix = "demo@sample:hooks/hooks.json:stop:0";
    for (first, second, expected) in [
        ("enabled=false", "enabled=false", "off"),
        ("enabled=false", "enabled=true", "not trusted"),
        ("enabled=false", &format!("trusted_hash='{HASH}'"), "runs"),
        ("enabled=true", &format!("trusted_hash='{HASH}'"), "not trusted"),
    ] {
        put(
            &home,
            ".codex/config.toml",
            &format!(
                "[plugins.'demo@sample']\nenabled=true\n[hooks.state.'{prefix}:0']\n{first}\n[hooks.state.'{prefix}:1']\n{second}"
            ),
        );
        assert_eq!(scan(&home, &stack).finish()["hooks"][0]["agents"]["codex"], expected);
    }
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn stack_preview_and_installed_state() {
    let (home, stack) = setup("preview");
    let text = DOC.replace("echo hello", "bash ${CLAUDE_PLUGIN_ROOT}/run.sh");
    put(&stack, "hooks/demo/hooks/hooks.json", &text);
    put(&stack, "hooks/demo/run.sh", "exit 0\n");
    put(&home, ".claude/plugins/cache/sample/demo/1/hooks/hooks.json", &text);
    put(&home, ".claude/settings.json", r#"{"enabledPlugins":{"demo@sample":true}}"#);
    for (setting, expected) in [(false, "off"), (true, "runs")] {
        put(&stack, "agents/stack.toml", &format!("[claude.enabledPlugins]\n\"demo@sample\"={setting}"));
        let doc = scan(&home, &stack).finish();
        let item = &doc["hooks"][0];
        assert_eq!(item["agents"]["claude"], expected);
        assert_eq!(item["scripts"].as_array().unwrap().len(), 1);
        assert_eq!(item["scripts"][0]["path"], json!(stack.join("hooks/demo/run.sh")));
        assert_eq!(item["scripts"][0]["text"], "exit 0\n");
        assert_eq!(item["source"], "stack");
    }
    fs::remove_dir_all(home).unwrap();
}
