use super::*;

#[test]
fn finds_skill_names() {
    let claude = r#"{"input":{"skill":"grilling"}} <command-name>/unslop</command-name> {"skill":"codex:rescue"}"#;
    let found: Vec<&str> =
        names_between(claude, "\"skill\":\"", '"').chain(names_between(claude, "<command-name>/", '<')).collect();
    assert_eq!(found, ["grilling", "codex:rescue", "unslop"]);
    assert_eq!(skill_key("~/p/skills/c", Some(Path::new("/h")), None), "/h/p/skills/c");
    assert_eq!(skill_key("skills/c", None, Some(Path::new("/w/plug"))), "/w/plug/skills/c");
    assert_eq!(skill_key("skills/c", None, None), "skills/c");
    assert_eq!(file_url_path("file:///Users/x/My%20Stack"), Path::new("/Users/x/My Stack"));
    let read = r#"{"payload":{"type":"item_completed","item":{"type":"CommandExecution","command":["cat","/nowhere/My Stack/skills/r/SKILL.md"]}}}"#;
    assert_eq!(codex_reads(read), ["/nowhere/My Stack/skills/r"]);
    let shell = r#"{"payload":{"type":"item_completed","item":{"type":"CommandExecution","command":["/bin/sh","-c","/bin/cat /nowhere/skills/r/SKILL.md"]}}}"#;
    assert_eq!(codex_reads(shell), ["/nowhere/skills/r"]);
    let wc = r#"{"payload":{"type":"item_completed","item":{"type":"CommandExecution","command":["wc","-c","/nowhere/My Stack/skills/r/SKILL.md"]}}}"#;
    assert_eq!(codex_reads(wc), ["/nowhere/My Stack/skills/r"]);
    assert_eq!(
        copilot_reads(
            r#"{"type":"tool.execution_start","data":{"toolName":"x","arguments":{"path":"/work/My Stack/skills/r/SKILL.md"}}}"#
        ),
        ["/work/My Stack/skills/r"]
    );
    assert_eq!(
        copilot_reads(
            r#"{"type":"tool.execution_start","data":{"toolName":"x","arguments":{"command":"/bin/cat /work/skills/r/SKILL.md"}}}"#
        ),
        ["/work/skills/r"]
    );
    assert_eq!(
        copilot_reads(
            r#"{"type":"tool.execution_start","data":{"toolName":"x","arguments":{"command":"cat /work/My\\ Stack/skills/r/SKILL.md"}}}"#
        ),
        ["/work/My Stack/skills/r"]
    );
    assert_eq!(
        copilot_reads(
            r#"{"type":"tool.execution_start","data":{"toolName":"x","arguments":"{\"path\":\"/w/My Stack/skills/r/SKILL.md\"}"}}"#
        ),
        ["/w/My Stack/skills/r"]
    );
    let options = r#"{"payload":{"type":"item_completed","item":{"type":"CommandExecution","command":["bash","--noprofile","-o","pipefail","-lc","cat /nowhere/skills/r/SKILL.md"]}}}"#;
    assert_eq!(codex_reads(options), ["/nowhere/skills/r"]);
    let dir = std::env::temp_dir().join(format!("whystack-copilot-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("workspace.yaml"), "id: x\ncwd: /nowhere/role\n").unwrap();
    let cwd = copilot_cwd(&dir.join("events.jsonl"));
    assert_eq!(cwd.as_deref(), Some(Path::new("/nowhere/role")));
    let counts = count_record(
        r#"{"type":"tool.execution_start","data":{"toolName":"x","arguments":{"command":"cat skills/r/SKILL.md"}}}"#,
        Kind::Copilot,
        cwd.as_deref(),
    );
    assert_eq!(counts.skills.keys().collect::<Vec<_>>(), ["/nowhere/role/skills/r"]);
    let _ = fs::remove_dir_all(&dir);
    assert!(copilot_reads(r#"{"type":"tool.execution_start","data":{"toolName":"create","arguments":{"file_text":"{\"command\":\"cat /work/skills/r/SKILL.md\"}"}}}"#).is_empty());
    assert!(
        copilot_reads(r#"{"type":"user.message","data":{"content":"Please explain skills/r/SKILL.md"}}"#).is_empty()
    );
    assert_eq!(
        copilot_reads(
            r#"{"type":"tool.execution_start","data":{"toolName":"x","arguments":{"command":"cd ../second && cat skills/r/SKILL.md"}}}"#
        ),
        ["../second/skills/r"]
    );
    assert_eq!(
        copilot_reads(
            r#"{"type":"tool.execution_start","data":{"toolName":"x","arguments":{"command":"bash -c 'cat /work/skills/r/SKILL.md'"}}}"#
        ),
        ["/work/skills/r"]
    );
}

#[test]
fn matches_stack_skills_and_servers_by_full_id() {
    let home = Path::new("/h");
    let market = json!({ "name": "whystack", "plugins": [{ "name": "whystack", "source": "./roles/core/core" }] });
    assert_eq!(plugin_of(&market, "role", "core"), "whystack");
    assert_eq!(plugin_of(&market, "tool", "figma"), "figma");
    let core =
        StackSkill { plugin: "whystack".into(), name: "grilling".into(), dir: "/none/grilling".into(), core: true };
    let role = StackSkill {
        plugin: "engineering".into(),
        name: "brainstorming".into(),
        dir: "/none/brainstorming".into(),
        core: false,
    };
    assert!(is_skill("grilling", &core, "whystack", home));
    assert!(is_skill("/h/.agents/skills/grilling", &core, "whystack", home));
    assert!(is_skill("engineering:brainstorming", &role, "whystack", home));
    assert!(is_skill(
        "/h/.codex/plugins/cache/whystack/engineering/1.0.0/skills/brainstorming",
        &role,
        "whystack",
        home
    ));
    assert!(!is_skill(
        "/h/.codex/plugins/cache/whystack/engineering/1.0.0/examples/skills/brainstorming",
        &role,
        "whystack",
        home
    ));
    assert!(!is_skill("brainstorming", &role, "whystack", home));
    assert!(!is_skill("superpowers:brainstorming", &role, "whystack", home));
    assert!(!is_skill("/p/.claude/skills/brainstorming", &role, "whystack", home));
    assert!(is_server("plugin_figma_figma", "figma", "figma"));
    assert!(is_server("figma", "figma", "figma"));
    assert!(!is_server("plugin_other_figma", "figma", "figma"));
}

#[test]
fn reads_only_new_full_lines() {
    let dir = std::env::temp_dir().join(format!("whystack-usage-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("log.jsonl");
    fs::write(&path, "{\"skill\":\"a\"}\n{\"skill\":\"b").unwrap();
    let (offset, text) = read_lines(&path, 0).unwrap();
    assert_eq!(count_text(&text, Kind::Claude, 5, None).since(0).skills.get("a"), Some(&1));
    assert!(!text.contains("\"b"));
    fs::write(&path, "{\"skill\":\"a\"}\n{\"skill\":\"b\"}\n").unwrap();
    let (_, rest) = read_lines(&path, offset).unwrap();
    assert_eq!(rest, "{\"skill\":\"b\"}\n");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn reads_compressed_logs() {
    let dir = std::env::temp_dir().join(format!("whystack-zst-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let frames: [u8; 54] = [
        40, 181, 47, 253, 4, 88, 113, 0, 0, 123, 34, 115, 107, 105, 108, 108, 34, 58, 34, 97, 34, 125, 10, 41, 74, 39,
        184, 40, 181, 47, 253, 4, 88, 113, 0, 0, 123, 34, 115, 107, 105, 108, 108, 34, 58, 34, 98, 34, 125, 10, 87, 38,
        161, 152,
    ];
    let path = dir.join("log.jsonl.zst");
    fs::write(&path, frames).unwrap();
    let (offset, text) = read_lines(&path, 0).unwrap();
    assert_eq!(offset, 54);
    assert_eq!(text, "{\"skill\":\"a\"}\n{\"skill\":\"b\"}\n");
    let mut files = Vec::new();
    logs(&dir, UNIX_EPOCH, 0, &mut files);
    assert_eq!(files.len(), 1);
    fs::write(dir.join("log.jsonl"), "").unwrap();
    files.clear();
    logs(&dir, UNIX_EPOCH, 0, &mut files);
    assert_eq!(files.len(), 1);
    assert!(files[0].0.ends_with("log.jsonl"));
    fs::write(&path, "not zstd").unwrap();
    assert!(read_lines(&path, 0).is_none());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn counts_each_record_on_its_day() {
    assert_eq!(days_from_civil(1970, 1, 1), 0);
    assert_eq!(days_from_civil(2000, 3, 1), 11_017);
    let day = |y, m, d| u64::try_from(days_from_civil(y, m, d)).unwrap();
    let text = "{\"skill\":\"old\",\"timestamp\":\"2026-09-01T10:00:00Z\"}\n\
                {\"skill\":\"new\",\"timestamp\":\"2026-11-20T10:00:00Z\"}\n\
                {\"skill\":\"none\"}\n";
    let counts = count_text(text, Kind::Claude, day(2026, 11, 21), None);
    let recent = counts.since(day(2026, 10, 22));
    assert_eq!(recent.skills.get("new"), Some(&1));
    assert_eq!(recent.skills.get("none"), Some(&1));
    assert_eq!(recent.skills.get("old"), None);
    assert_eq!(counts.since(0).skills.get("old"), Some(&1));
}

#[test]
fn finds_mcp_calls() {
    let claude = r#"{"name":"mcp__pencil__get_style","defer_loading":true} {"type":"tool_use","id":"toolu_1","name":"mcp__pencil__execute","input":{}} {"type":"tool_use","id":"toolu_2","name":"Bash"}"#;
    let found: Vec<&str> = value_after(claude, "\"type\":\"tool_use\",", "name").filter_map(mcp_server).collect();
    assert_eq!(found, ["pencil"]);
    let codex = r#"{"payload":{"type":"item_completed","item":{"type":"McpToolCall","id":"x","server":"codex_apps","tool":"drive.list"}}}"#;
    assert_eq!(value_after(codex, "\"type\":\"McpToolCall\",", "server").collect::<Vec<_>>(), ["codex_apps"]);
}

#[test]
fn counts_a_codex_read_once() {
    let read = r#"{"type":"event_msg","payload":{"type":"item_completed","item":{"type":"CommandExecution","command":["/bin/zsh","-lc","cat ~/.agents/skills/unslop/SKILL.md ~/.agents/skills/bro/SKILL.md ~/.agents/skills/unslop/SKILL.md"],"aggregated_output":"see skills/grilling/SKILL.md"}}}"#;
    let call = r#"{"type":"response_item","payload":{"type":"custom_tool_call","name":"exec","input":"cat ~/.agents/skills/unslop/SKILL.md"}}"#;
    let said = r#"{"type":"response_item","payload":{"type":"message","role":"assistant","content":"I read skills/unslop/SKILL.md"}}"#;
    let text = [read, call, said, "{\"type\":\"world_state\",\"skills/unslop/SKILL.md\"}"].join("\n");
    let counts = count_record(&text, Kind::Codex, None);
    let key = |name: &str| skill_key(&format!("~/.agents/skills/{name}"), home().as_deref(), None);
    assert_eq!(counts.skills.get(&key("unslop")), Some(&1));
    assert_eq!(counts.skills.get(&key("bro")), Some(&1));
    assert_eq!(counts.skills.len(), 2);
}

#[test]
fn finds_the_sessions_of_one_project() {
    let (logs, dir) = (Path::new("/h/.claude/projects"), Path::new("/h/work/my.app"));
    let is = |folder: &str| is_of(dir, &logs.join(folder).join("a.jsonl"), Kind::Claude, logs);
    assert_eq!(claude_folder(dir), "-h-work-my-app");
    assert!(is("-h-work-my-app"));
    assert!(is("-h-work-my-app--claude-worktrees-fix"));
    assert!(!is("-h-work-my-app-two"));
}
