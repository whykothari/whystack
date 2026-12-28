use super::*;

#[test]
fn reads_the_agents_reports_without_commands_or_errors() {
    let pi = parse_pi(
        r#"{"servers":[{"name":"a","enabled":true,"state":"needs-auth","transport":"https://a.example/mcp"},
        {"name":"b","enabled":true,"state":"failed","error":"private","transport":"nosuch"},
        {"name":"c","enabled":false,"state":"disabled","transport":"x"}],"errors":[]}"#,
    )
    .unwrap();
    assert_eq!(pi[0].1, row("needs_login", true));
    assert_eq!(pi[1].1, row("failed", false));
    assert_eq!(pi[2].1, row("disabled", false));
    let grok = parse_doctor(
        r#"{"servers":[{"name":"a","transport":"http","target":"private","source":"config","healthy":false,
        "checks":[{"label":"server started","passed":true},{"label":"needs sign-in","passed":false}]},
        {"name":"b","transport":"stdio","source":"~/.claude.json","healthy":false,"checks":[{"label":"disabled in config","passed":false}]},
        {"name":"c","transport":"stdio","source":"config","healthy":true,"checks":[]}]}"#,
    )
    .unwrap();
    assert_eq!(grok[0].1, row("needs_login", true));
    assert_eq!(grok[1].1, json!({"state":"disabled","remote":false,"inherited":true}));
    assert_eq!(grok[2].1, row("ok", false));
}

fn put(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

#[test]
fn a_project_adds_its_own_servers_and_offs() {
    let home = std::env::temp_dir().join(format!("whystack-mcp-live-{}", std::process::id()));
    let dir = home.join("p");
    put(&home.join(".pi/agent/mcp.json"), r#"{"mcpServers":{"a":{"command":"x"}}}"#);
    put(&dir.join(".pi/mcp.json"), r#"{"mcpServers":{"a":{"enabled":false},"b":{"url":"https://b.example/mcp"}}}"#);
    let mut pi = settings("pi", &home, false).unwrap();
    project_entries("pi", &home, &dir, &mut pi).unwrap();
    let rows = merged("pi", pi, vec![("b".into(), row("needs_login", true)), ("plugin".into(), row("ok", false))]);
    assert_eq!(rows[0].1, row("disabled", false));
    assert_eq!(rows[1].1, row("needs_login", true));
    assert!(rows[2].1["why"].is_string());
    assert_eq!(sign_in_args("pi", "login", &home, &dir, "b"), ["mcp", "login", "b", "-l"]);
    assert_eq!(sign_in_args("pi", "login", &home, &dir, "a"), ["mcp", "login", "a"]);
    assert_eq!(sign_in_args("opencode", "login", &home, &dir, "b"), ["mcp", "auth", "b"]);
    put(&home.join(".copilot/mcp-config.json"), r#"{"mcpServers":{"a":{"command":"x"},"b":{"command":"x"}}}"#);
    put(&dir.join(COPILOT_SHARED), r#"{"disabledMcpServers":["a"]}"#);
    put(&dir.join(COPILOT_LOCAL), r#"{"disabledMcpServers":["b"]}"#);
    let mut copilot = settings("copilot", &home, false).unwrap();
    project_entries("copilot", &home, &dir, &mut copilot).unwrap();
    assert!(copilot["a"]["why"].is_string() && copilot["a"]["enabled"] == false);
    assert!(copilot["b"]["why"].is_null() && copilot["b"]["enabled"] == false);
    fs::remove_dir_all(&home).unwrap();
}
