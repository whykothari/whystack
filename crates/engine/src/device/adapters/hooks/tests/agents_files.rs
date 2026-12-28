use super::*;
use whystack_stack::{
    plugins::{CLAUDE_MARKETPLACE, CODEX_MARKETPLACE},
    stack_files::{read_json, toml_json},
};
const SAVE: &str = "/api/hooks/save";
const OFF: &str = "/api/hooks/off";
const ALL: [&str; 9] = ["claude", "codex", "antigravity", "copilot", "vscode", "cursor", "grok", "opencode", "pi"];
const FLAT: &str = r#"{"version":1,"keep":true,"hooks":{"EVENT":[{"matcher":"x","command":"./a.sh","LIMIT":10,"extra":1},{"command":"./b.sh"}]}}"#;

fn setup(name: &str) -> (PathBuf, PathBuf) {
    let home = fixture(name);
    let stack = home.join("stack");
    for file in [CLAUDE_MARKETPLACE, CODEX_MARKETPLACE] {
        put(&stack, file, r#"{"name":"sample","plugins":[]}"#);
    }
    put(&stack, "agents/stack.toml", "flag = true\n");
    (home, stack)
}

fn scan<'a>(home: &'a Path, stack: &'a Path) -> Page<'a> {
    let mut p = Page::new(home, Some(stack), ALL.map(str::to_owned).to_vec(), Errors::default());
    p.scan(&[home.join("project")]);
    p
}

fn run(home: &Path, stack: &Path, path: &str, body: &Value) -> Result<(), String> {
    let (changes, ..) = scan(home, stack).plan(path, body)?;
    changes.apply(home, Some(stack), false).map(|_| ())
}

fn hook(home: &Path, stack: &Path, name: &str) -> Value {
    let doc = scan(home, stack).finish();
    assert_eq!(doc["errors"], json!([]));
    doc["hooks"].as_array().unwrap().iter().find(|h| h["name"] == name).cloned().unwrap_or_default()
}

fn create(home: &Path, stack: &Path, agents: &[&str]) {
    let text = r#"{"hooks":{"PreToolUse":[{"matcher":"Bash","hooks":[{"type":"command","command":"bash ${CLAUDE_PLUGIN_ROOT}/run.sh","timeout":5}]}]}}"#;
    run(home, stack, SAVE, &json!({"new":true,"name":"demo","agents":agents,"json":text})).unwrap();
    put(stack, "hooks/demo/run.sh", "exit 2\n");
}

fn files(event: [&str; 2]) -> [(&'static str, &'static str, &'static str, String); 4] {
    let flat = |limit: &str| FLAT.replace("EVENT", event[0]).replace("LIMIT", limit);
    let groups = r#"[{"matcher":"x","extra":1,"hooks":[{"type":"command","command":"./a.sh","timeout":10},{"type":"command","command":"./b.sh"}]}]"#;
    [
        (
            "antigravity",
            ".gemini/config/hooks.json",
            ".agents/hooks.json",
            format!(r#"{{"mine":{{"{}":{groups}}}}}"#, event[1]),
        ),
        (
            "copilot",
            ".copilot/hooks/own.json",
            ".github/hooks/own.json",
            flat("timeoutSec").replace("command\":\"./", "bash\":\"./"),
        ),
        ("cursor", ".cursor/hooks.json", ".cursor/hooks.json", flat("timeout")),
        (
            "grok",
            ".grok/hooks/own.json",
            ".grok/hooks/own.json",
            format!(r#"{{"keep":true,"hooks":{{"{}":{groups}}}}}"#, event[1]),
        ),
    ]
}

#[test]
fn each_agent_reads_and_switches_its_own_file() {
    for (agent, home_file, project_file, text) in files(["preToolUse", "PreToolUse"]) {
        for (root, file) in [("", home_file), ("project/", project_file)] {
            let (home, stack) = setup(&format!("native-{agent}-{}", root.len()));
            let file = format!("{root}{file}");
            put(&home, &file, &text);
            let before: Value = serde_json::from_str(&text).unwrap();
            let item = hook(&home, &stack, "a.sh");
            assert_eq!(item["agents"][agent], "runs", "{file}");
            assert_eq!(item["entries"][0]["event"], "PreToolUse");
            assert_eq!(item["entries"][0]["matcher"], "x");
            assert_eq!(item["entries"][0]["timeout"], 10);
            let body = |on: bool| json!({"id":item["id"],"agents":[agent],"on":on});
            run(&home, &stack, OFF, &body(false)).unwrap();
            let off = hook(&home, &stack, "a.sh");
            assert_eq!((&off["id"], &off["agents"][agent]), (&item["id"], &json!("off")));
            assert_eq!(hook(&home, &stack, "b.sh")["agents"][agent], "runs");
            assert!(!fs::read_to_string(home.join(&file)).unwrap().contains("a.sh"));
            run(&home, &stack, OFF, &body(true)).unwrap();
            assert_eq!(read_json(&home.join(&file)).unwrap(), before, "{file}");
            fs::remove_dir_all(home).unwrap();
        }
    }
}

#[test]
fn each_agent_file_takes_edit_and_remove() {
    let edited = r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"./c.sh","timeout":3}]}]}}"#;
    for (agent, file, _, text) in files(["preToolUse", "PreToolUse"]) {
        let (home, stack) = setup(&format!("edit-{agent}"));
        put(&home, file, &text);
        let id = hook(&home, &stack, "a.sh")["id"].clone();
        run(&home, &stack, "/api/hooks/edit", &json!({"id":id,"text":edited})).unwrap();
        let item = hook(&home, &stack, "c.sh");
        assert_eq!(item["agents"][agent], "runs");
        assert_eq!((&item["entries"][0]["event"], &item["entries"][0]["timeout"]), (&json!("Stop"), &json!(3)));
        run(&home, &stack, "/api/hooks/remove", &json!({"id":item["id"]})).unwrap();
        assert!(hook(&home, &stack, "c.sh").is_null());
        assert_eq!(hook(&home, &stack, "b.sh")["agents"][agent], "runs");
        fs::remove_dir_all(home).unwrap();
    }
}

#[test]
fn a_stack_hook_goes_into_each_agent_file_and_out_again() {
    let command = |stack: &Path| format!("bash {}/run.sh", stack.join("hooks/demo").display());
    for (agent, file, event) in [
        ("antigravity", ".gemini/config/hooks.json", "PreToolUse"),
        ("copilot", ".copilot/hooks/whystack.json", "preToolUse"),
        ("cursor", ".cursor/hooks.json", "preToolUse"),
        ("grok", ".grok/hooks/whystack.json", "PreToolUse"),
    ] {
        let (home, stack) = setup(&format!("stack-{agent}"));
        create(&home, &stack, &[]);
        let own = match agent {
            "antigravity" => json!({"mine":{"Stop":[{"hooks":[{"type":"command","command":"date"}]}]}}),
            "grok" => json!({"hooks":{"Stop":[{"hooks":[{"type":"command","command":"date"}]}]}}),
            _ => json!({"version":1,"hooks":{"stop":[{"command":"date"}]}}),
        };
        put(&home, file, &own.to_string());
        let item = hook(&home, &stack, "demo");
        assert_eq!((&item["agents"][agent], &item["setup"][agent]["can"]), (&json!("not set"), &json!(true)));
        let body = |on: bool| json!({"id":item["id"],"agents":[agent],"on":on});
        run(&home, &stack, OFF, &body(true)).unwrap();
        let doc = read_json(&home.join(file)).unwrap();
        let entry = if agent == "antigravity" { &doc["whystack-demo"] } else { &doc["hooks"] }[event][0].clone();
        assert!(entry.to_string().contains(&command(&stack)), "{entry}");
        let on = scan(&home, &stack).finish();
        assert_eq!(on["hooks"].as_array().unwrap().len(), 2, "{on}");
        assert_eq!(hook(&home, &stack, "demo")["agents"][agent], "runs");
        assert!(run(&home, &stack, "/api/hooks/refresh", &json!({"id":item["id"]})).is_ok());
        assert_eq!(read_json(&home.join(file)).unwrap(), doc);
        run(&home, &stack, OFF, &body(false)).unwrap();
        assert_eq!(read_json(&home.join(file)).unwrap(), own);
        assert_eq!(hook(&home, &stack, "demo")["agents"][agent], "off");
        assert_eq!(toml_json(&stack.join("agents/stack.toml")).unwrap()["flag"], true);
        fs::remove_dir_all(home).unwrap();
    }
}

#[test]
fn a_hook_that_comes_through_claude_is_not_copied() {
    let (home, stack) = setup("double");
    let doc = r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"date"}]}]}}"#;
    put(&home, ".claude/settings.json", doc);
    let item = hook(&home, &stack, "date");
    for agent in ["cursor", "grok"] {
        assert_eq!(item["agents"][agent], "runs through Claude");
        for on in [true, false] {
            let error = run(&home, &stack, OFF, &json!({"id":item["id"],"agents":[agent],"on":on})).unwrap_err();
            assert!(error.contains("runs through Claude"), "{error}");
        }
    }
    assert_eq!(item["agents"]["antigravity"], "not set");
    put(&home, ".grok/config.toml", "[compat.claude]\nhooks = false\n");
    assert_eq!(hook(&home, &stack, "date")["agents"]["grok"], "not set");
    put(&home, ".cursor/hooks.json", r#"{"version":1,"hooks":{"stop":[{"command":"date"}]}}"#);
    let twice = hook(&home, &stack, "date");
    assert_eq!(twice["agents"]["cursor"], "runs");
    assert_eq!(twice["agents"]["grok"], "not set");
    assert!(twice["problems"].as_array().unwrap().iter().any(|p| p["check"] == "twice"));
    put(&home, ".grok/config.toml", "[features]\ncursor_hook_entries = true\n[compat.claude]\nhooks = false\n");
    assert_eq!(hook(&home, &stack, "date")["agents"]["grok"], "runs through Cursor");
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn a_moved_hook_stays_on_in_its_agents() {
    let (home, stack) = setup("move");
    put(&home, ".claude/settings.json", r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"date"}]}]}}"#);
    put(&home, ".cursor/hooks.json", r#"{"version":1,"hooks":{"stop":[{"command":"date"}]}}"#);
    let id = hook(&home, &stack, "date")["id"].clone();
    run(&home, &stack, "/api/hooks/move", &json!({"id":id})).unwrap();
    let item = hook(&home, &stack, "date");
    assert_eq!((&item["source"], &item["agents"]["cursor"]), (&json!("stack"), &json!("runs")));
    assert_eq!(read_json(&home.join(".cursor/hooks.json")).unwrap()["hooks"]["stop"], json!([{"command":"date"}]));
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn a_stack_hook_in_claude_reaches_grok() {
    let (home, stack) = setup("plugin");
    create(&home, &stack, &["claude", "grok", "cursor"]);
    assert!(!home.join(".grok").exists());
    assert!(home.join(".cursor/hooks.json").exists());
    let text = fs::read_to_string(stack.join("hooks/demo/hooks/hooks.json")).unwrap();
    put(&home, ".claude/plugins/cache/sample/demo/1/hooks/hooks.json", &text);
    put(&home, ".claude/settings.json", r#"{"enabledPlugins":{"demo@sample":true}}"#);
    assert_eq!(hook(&home, &stack, "demo")["agents"]["grok"], "runs through Claude");
    put(&home, ".grok/config.toml", "[plugins]\ndisabled = [\"demo\"]\n");
    assert_eq!(hook(&home, &stack, "demo")["agents"]["grok"], "not set");
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn limits_are_shown() {
    let (home, stack) = setup("limits");
    create(&home, &stack, &["antigravity", "vscode"]);
    let item = hook(&home, &stack, "demo");
    for agent in ["antigravity", "copilot", "vscode"] {
        assert_eq!(item["agents"][agent], "runs", "{agent}");
    }
    let checks: Vec<_> = item["problems"].as_array().unwrap().iter().filter(|p| p["ok"] == false).collect();
    assert!(checks.iter().any(|p| p["check"] == "exit") && checks.iter().any(|p| p["check"] == "input"));
    assert!(item["notes"]["vscode"][0].as_str().unwrap().contains("share one hook file"));
    for (agent, name) in [("opencode", "OpenCode"), ("pi", "Pi")] {
        assert_eq!(item["agents"][agent], "not supported");
        assert_eq!(item["reasons"][agent], format!("{name} has no command hooks"));
        assert!(run(&home, &stack, OFF, &json!({"id":item["id"],"agents":[agent],"on":true})).is_err());
    }
    let text = r#"{"hooks":{"PermissionRequest":[{"hooks":[{"type":"command","command":"date"}]}]}}"#;
    put(&home, ".claude/settings.json", text);
    let item = hook(&home, &stack, "date");
    assert_eq!(item["reasons"]["cursor"], "Cursor does not support PermissionRequest");
    assert_eq!(item["setup"]["cursor"]["can"], false);
    assert_eq!(item["setup"]["copilot"]["can"], true);
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn a_broken_agent_file_is_not_changed() {
    let (home, stack) = setup("broken");
    create(&home, &stack, &[]);
    put(&home, ".cursor/hooks.json", "{");
    let id = scan(&home, &stack).items.values().next().unwrap()["id"].clone();
    assert!(run(&home, &stack, OFF, &json!({"id":id,"agents":["cursor"],"on":true})).is_err());
    assert_eq!(fs::read_to_string(home.join(".cursor/hooks.json")).unwrap(), "{");
    fs::remove_dir_all(home).unwrap();
}
