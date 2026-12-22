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

#[test]
fn create_preview_edit_and_switch() {
    let (home, stack) = setup("save");
    let p = scan(&home, &stack);
    let mut body = json!({"new":true,"name":"demo","agents":["claude"],"entries":[{"event":"Stop","command":"date","timeout":10,"onFailure":"block"}],"dry":true});
    assert_eq!(p.execute(SAVE, &body).unwrap()["files"].as_array().unwrap().len(), 6);
    assert!(!stack.join("hooks").exists());
    body["dry"] = json!(false);
    assert!(p.execute(SAVE, &body).unwrap()["next"].is_string());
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
    for text in ["{", "{}", "{\"hooks\":{\"Stop\":[{}]}}"] {
        assert!(p.execute(SAVE, &json!({"name":"demo","new":false,"json":text})).is_err());
    }
    p.execute(SAVE, &json!({"name":"demo","new":false,"json":DOC})).unwrap();
    let p = scan(&home, &stack);
    let item = p.items.values().next().unwrap();
    assert_eq!(item["files"]["json"], DOC);
    assert_eq!(item["agents"]["codex"], "off");
    assert_eq!(item["kind"], "plugin");
    p.execute(OFF, &json!({"id":first(&p),"agents":["claude"],"on":false})).unwrap();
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
    let out = p.execute(OFF, &json!({"id":first(&p),"agents":["claude"],"on":false})).unwrap();
    assert_eq!(out["name"], "echo-2");
    let cfg = toml_json(&stack.join("agents/stack.toml")).unwrap();
    assert_eq!(cfg["claude"]["enabledPlugins"]["echo-2@sample"], false);
    assert_eq!(cfg["codex"]["plugins"]["echo-2@sample"]["enabled"], true);
    for file in [".claude/settings.json", ".codex/hooks.json"] {
        assert!(read_json(&home.join(file)).unwrap()["hooks"]["Stop"].is_null());
        assert!(
            fs::read_dir(home.join(".whystack/trash"))
                .unwrap()
                .flatten()
                .any(|e| fs::read_to_string(e.path().join(file)).is_ok_and(|v| v == DOC))
        );
    }
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn legacy_block_becomes_plugin() {
    let (home, stack) = setup("block");
    let (top, next) =
        ("# My stack.\n[ui]\ntheme = \"auto\" # or dark\n", "# Plugins that I use.\n[claude.enabledPlugins]\n");
    put(&stack, "agents/stack.toml", &format!("{top}\n[[claude.hooks.Stop]]\nhooks = [{{command='date'}}]\n\n{next}"));
    let p = scan(&home, &stack);
    p.execute(MOVE, &json!({"id":first(&p)})).unwrap();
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
    p.execute(MOVE, &json!({"id":id})).unwrap();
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
        p.execute(OFF, &json!({"id":id,"agents":"all","on":on})).unwrap();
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
    assert!(plan.apply(&home, Some(&stack), false).is_err());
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
