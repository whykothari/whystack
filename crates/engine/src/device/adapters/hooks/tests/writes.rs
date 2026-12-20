use super::*;
use whystack_stack::{
    plugins::{CLAUDE_MARKETPLACE, CODEX_MARKETPLACE},
    stack_files::{read_json, toml_json},
};
const SAVE: &str = "/api/hooks/save";
const MOVE: &str = "/api/hooks/move";
const OFF: &str = "/api/hooks/off";
const TRUST: &str = "/api/hooks/trust";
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
    assert_eq!(manifest, read_json(&root.join(".claude-plugin/plugin.json")).unwrap());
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
    put(&stack, "agents/stack.toml", "[[claude.hooks.Stop]]\nhooks = [{command='date'}]\n");
    let p = scan(&home, &stack);
    p.execute(MOVE, &json!({"id":first(&p)})).unwrap();
    let config = toml_json(&stack.join("agents/stack.toml")).unwrap();
    assert!(config["claude"]["hooks"]["Stop"].is_null());
    assert_eq!(config["claude"]["enabledPlugins"]["date@sample"], true);
    assert!(stack.join("hooks/date/hooks/hooks.json").exists());
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn project_round_trip() {
    let (home, stack) = setup("restore");
    let file = "project/.claude/settings.local.json";
    put(&home, file, DOC);
    let id = first(&scan(&home, &stack));
    for on in [false, true] {
        let p = scan(&home, &stack);
        assert_eq!(first(&p), id);
        p.execute(OFF, &json!({"id":id,"agents":"all","on":on})).unwrap();
        let doc = toml_json(&home.join("project/.whystack/config.toml")).unwrap();
        if !on {
            assert_eq!(doc["hooks"]["off"][0]["raw"]["command"], "echo hello");
            assert_eq!(scan(&home, &stack).finish()["hooks"][0]["agents"]["claude"], "off");
        }
    }
    assert_eq!(read_json(&home.join(file)).unwrap(), serde_json::from_str::<Value>(DOC).unwrap());
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn inline_manifest_trust_preserves_config() {
    let (home, stack) = setup("inline");
    let key = "demo@sample:plugin.json#hooks[0]:stop:0:0";
    let config = format!(
        "# keep\n[plugins.\"demo@sample\"]\nenabled = true\n[hooks.state.\"{key}\"]\ntrusted_hash = 'old' # note\n[other]\nflag=true\n"
    );
    put(&home, ".codex/config.toml", &config);
    put(&home, ".codex/plugins/cache/sample/demo/1/plugin.json", &format!("{{\"hooks\":[{DOC}]}}"));
    let p = scan(&home, &stack);
    p.execute(TRUST, &json!({"id":first(&p),"agent":"codex"})).unwrap();
    let text = fs::read_to_string(home.join(".codex/config.toml")).unwrap();
    assert!(text.starts_with("# keep\n[plugins."));
    assert!(text.contains(" # note\n"));
    assert!(text.ends_with("[other]\nflag=true\n"));
    let config = whystack_base::toml_text::parse(&text).unwrap();
    assert_eq!(config["hooks"]["state"][key]["trusted_hash"], HASH);
    assert!(config["hooks"]["state"][key]["trusted_content_hash"].is_string());
    assert_eq!(scan(&home, &stack).finish()["hooks"][0]["agents"]["codex"], "runs");
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn modules_are_one_mod() {
    let (home, stack) = setup("modules");
    put(&stack, "mods/demo/hooks/hooks.json", r#"{"description":"demo","modules":["one","two"]}"#);
    let result = scan(&home, &stack).finish();
    assert_eq!(result["errors"], json!([]));
    assert_eq!(result["counts"]["total"], 1);
    assert_eq!(result["hooks"][0]["kind"], "mod");
    assert_eq!(result["hooks"][0]["modules"], json!(["one", "two"]));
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
fn outside_trust_appends_to_config() {
    let (home, stack) = setup("outside-trust");
    put(&home, ".codex/hooks.json", DOC);
    put(&home, ".codex/config.toml", "# keep\nflag=true");
    let p = scan(&home, &stack);
    p.execute(TRUST, &json!({"id":first(&p),"agent":"codex"})).unwrap();
    let text = fs::read_to_string(home.join(".codex/config.toml")).unwrap();
    assert!(text.starts_with("# keep\nflag=true\n[hooks.state."));
    assert!(text.contains(HASH));
    assert_eq!(scan(&home, &stack).finish()["hooks"][0]["agents"]["codex"], "runs");
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn stack_preview_and_installed_state() {
    let (home, stack) = setup("preview");
    let text = DOC.replace("echo hello", "bash ${CLAUDE_PLUGIN_ROOT}/run.sh");
    put(&stack, "hooks/demo/hooks/hooks.json", &text);
    put(&stack, "hooks/demo/run.sh", "");
    put(&home, ".claude/plugins/cache/sample/demo/1/hooks/hooks.json", &text);
    put(&home, ".claude/settings.json", r#"{"enabledPlugins":{"demo@sample":true}}"#);
    for (setting, expected) in [(false, "off"), (true, "runs")] {
        put(&stack, "agents/stack.toml", &format!("[claude.enabledPlugins]\n\"demo@sample\"={setting}"));
        let doc = scan(&home, &stack).finish();
        let item = &doc["hooks"][0];
        assert_eq!(item["agents"]["claude"], expected);
        assert_eq!(item["files"]["script"], json!(stack.join("hooks/demo/run.sh")));
        assert_eq!(item["source"], "stack");
    }
    fs::remove_dir_all(home).unwrap();
}
