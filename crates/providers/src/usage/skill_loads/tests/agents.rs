use super::*;

const DAY: u64 = 1;

fn counts(text: &str, kind: Kind) -> DayCounts {
    count_text(text, kind, 0, Some(Path::new("/nowhere"))).since(DAY)
}

fn pairs(loads: &Loads) -> Vec<(&str, u64)> {
    let mut list: Vec<(&str, u64)> = loads.iter().map(|(k, n)| (k.as_str(), *n)).collect();
    list.sort_unstable();
    list
}

#[test]
fn counts_antigravity_calls() {
    let log = r#"{"created_at":"1970-01-02T00:00:00Z","tool_calls":[{"name":"read_file","args":{"Path":"\"/nowhere/skills/a/SKILL.md\""}},{"name":"read_file","args":{"Path":"\"/nowhere/b.md\""}},{"name":"write_file","args":{"Path":"\"/nowhere/skills/c/SKILL.md\""}}]}
{broken
{"created_at":"1970-01-02T00:00:09Z","tool_calls":[{"name":"call_mcp_tool","args":{"Arguments":"{}","ServerName":"\"figma\"","ToolName":"\"open\""}},{"name":"run_command","args":{"CommandLine":"\"cat /nowhere/skills/a/SKILL.md\""}}]}"#;
    let out = counts(log, Kind::Antigravity);
    assert_eq!(pairs(&out.skills), [("/nowhere/skills/a", 2)]);
    assert_eq!(pairs(&out.mcp), [("figma", 1)]);
}

#[test]
fn counts_copilot_skills_and_servers() {
    let log = r#"{"type":"skill.invoked","timestamp":"1970-01-02T00:00:00Z","data":{"name":"a","path":"/nowhere/skills/a/SKILL.md","content":"x"}}
{"type":"skill.invoked","timestamp":"1970-01-02T00:00:00Z","data":{"name":"b","path":"/cache/b/SKILL.md","pluginName":"tools","content":"x"}}
{"type":"skill.invoked","checkpoint":true,"timestamp":"1970-01-02T00:00:00Z","data":{"name":"a","path":"/nowhere/skills/a/SKILL.md"}}
{"type":"tool.execution_start","timestamp":"1970-01-02T00:00:00Z","data":{"toolName":"figma-open","mcpServerName":"figma","arguments":{}}}"#;
    let out = counts(log, Kind::Copilot);
    assert_eq!(pairs(&out.skills), [("/nowhere/skills/a", 1), ("tools:b", 1)]);
    assert_eq!(pairs(&out.mcp), [("figma", 1)]);
}

#[test]
fn counts_each_grok_call_once() {
    let update = |body: &str| {
        format!(r#"{{"timestamp":86400,"method":"session/update","params":{{"sessionId":"s","update":{{{body}}}}}}}"#)
    };
    let log = [
        update(r#""sessionUpdate":"tool_call","toolCallId":"1","kind":"read","rawInput":{}"#),
        update(
            r#""sessionUpdate":"tool_call_update","toolCallId":"1","rawInput":{"target_file":"skills/a/SKILL.md"},"locations":[{"path":"/nowhere/skills/a/SKILL.md"}]"#,
        ),
        update(
            r#""sessionUpdate":"tool_call","toolCallId":"2","kind":"read","rawInput":{"skill":"b"},"locations":[{"path":"/x/b/SKILL.md"}]"#,
        ),
        update(
            r#""sessionUpdate":"tool_call","toolCallId":"3","kind":"other","rawInput":{"tool_name":"figma__open","tool_input":{}}"#,
        ),
        update(
            r#""sessionUpdate":"tool_call_update","toolCallId":"3","rawInput":{"tool_name":"figma__open","tool_input":{}}"#,
        ),
        update(r#""sessionUpdate":"tool_call","toolCallId":"4","kind":"edit","rawInput":{"path":"/x/c/SKILL.md"}"#),
        "{broken".to_string(),
    ]
    .join("\n");
    let out = counts(&log, Kind::Grok);
    assert_eq!(pairs(&out.skills), [("/nowhere/skills/a", 1), ("b", 1)]);
    assert_eq!(pairs(&out.mcp), [("figma", 1)]);
}

#[test]
fn counts_pi_calls_and_skill_commands() {
    let log = r#"{"type":"message","timestamp":"1970-01-02T00:00:00.000Z","message":{"role":"assistant","content":[{"type":"text","text":"read skills/z/SKILL.md"},{"type":"toolCall","id":"1","name":"read","arguments":{"path":"skills/a/SKILL.md"}},{"type":"toolCall","id":"2","name":"mcp__figma__open","arguments":{}},{"type":"toolCall","id":"3","name":"write","arguments":{"path":"skills/c/SKILL.md"}}]}}
{"type":"message","timestamp":"1970-01-02T00:00:01.000Z","message":{"role":"user","content":[{"type":"text","text":"<skill name=\"b\" location=\"/nowhere/skills/b/SKILL.md\">\nx\n</skill>"}]}}
{broken
{"type":"message","timestamp":"1970-01-02T00:00:02.000Z","message":{"role":"toolResult","toolName":"codemode","nestedCalls":{"complete":true,"calls":[{"id":"n","name":"mcp__linear__list","status":"ok"}]}}}"#;
    let out = counts(log, Kind::Pi);
    assert_eq!(pairs(&out.skills), [("/nowhere/skills/a", 1), ("/nowhere/skills/b", 1)]);
    assert_eq!(pairs(&out.mcp), [("figma", 1), ("linear", 1)]);
}

#[test]
fn scans_only_the_session_log_of_each_agent() {
    let dir = std::env::temp_dir().join(format!("whystack-scan-{}", std::process::id()));
    let logs_dir = dir.join("s/.system_generated/logs");
    fs::create_dir_all(&logs_dir).unwrap();
    for name in ["transcript.jsonl", "transcript_full.jsonl"] {
        fs::write(logs_dir.join(name), "{}\n").unwrap();
    }
    for name in ["updates.jsonl", "chat_history.jsonl", "usage.json"] {
        fs::write(dir.join("s").join(name), "{}\n").unwrap();
    }
    let found = |kind: Kind, tokens: bool| {
        let source = SOURCES.iter().position(|s| s.kind == kind).unwrap();
        let mut files = Vec::new();
        scan(&dir, UNIX_EPOCH, source, tokens, &mut files);
        let names: Vec<String> =
            files.iter().map(|f| f.0.file_name().unwrap().to_string_lossy().into_owned()).collect();
        names.join(" ")
    };
    assert_eq!(found(Kind::Antigravity, true), "transcript.jsonl");
    assert_eq!(found(Kind::Grok, true), "usage.json");
    assert_eq!(found(Kind::Grok, false), "updates.jsonl");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn finds_the_folder_of_grok_and_pi_sessions() {
    let dir = std::env::temp_dir().join(format!("whystack-cwd-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("summary.json"), r#"{"info":{"cwd":"/w/app"}}"#).unwrap();
    fs::write(dir.join("pi.jsonl"), "{\"type\":\"session\",\"cwd\":\"/w/app\"}\n").unwrap();
    let is = |kind: Kind, name: &str| is_of(Path::new("/w/app"), &dir.join(name), kind, Path::new("/none"));
    assert!(is(Kind::Grok, "updates.jsonl"));
    assert!(is(Kind::Pi, "pi.jsonl"));
    assert!(!is(Kind::Antigravity, "transcript.jsonl"));
    fs::remove_dir_all(&dir).unwrap();
}
