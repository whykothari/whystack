use super::*;

#[test]
fn saves_and_reads_the_last_check() {
    let dir = std::env::temp_dir().join(format!("whystack-mcp-saved-{}", std::process::id()));
    let file = dir.join("state").join(SAVED);
    assert_eq!(load(&file), None);
    let first = json!({ "agents": ["claude"], "servers": [{ "name": "a", "claude": { "state": "ok" } }], "checkedAt": 1 });
    save_with(&file, &first.to_string(), Some(0o600)).unwrap();
    assert_eq!(load(&file), Some(first));
    let second = json!({ "agents": ["claude", "codex"], "servers": [], "checkedAt": 2 });
    save_with(&file, &second.to_string(), Some(0o600)).unwrap();
    assert_eq!(load(&file), Some(second));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&file).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    std::fs::write(&file, "{ not json").unwrap();
    assert_eq!(load(&file), None);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn reads_claude_list() {
    let text = "Checking MCP server health…\n\n\
        plugin:canva:canva: https://mcp.canva.com/mcp (HTTP) - ⚠ Needs authentication\n\
        pencil: /x/pen --stdio - ✔ Connected\n\
        team: https://a.example/mcp (HTTP) - ⏸ Pending approval\n\
        claude.ai Figma: https://mcp.figma.com/mcp - ! Needs authentication\n";
    let rows = parse_claude(text);
    let names: Vec<&str> = rows.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(
        names,
        ["plugin:canva:canva", "pencil", "team", "claude.ai Figma"]
    );
    let with_url = |mut value: Value, url: &str| {
        value["url"] = json!(url);
        value["endpoint"] = json!(url);
        value
    };
    assert_eq!(
        rows[0].1,
        with_url(row("needs_login", true), "https://mcp.canva.com/mcp")
    );
    assert_eq!(rows[1].1, row("ok", false));
    assert_eq!(
        rows[2].1,
        with_url(row("pending", true), "https://a.example/mcp")
    );
    assert_eq!(
        rows[3].1,
        with_url(row("needs_login", true), "https://mcp.figma.com/mcp")
    );
    assert_eq!(
        shown_url("https://a.example/mcp/?key=1#x"),
        "https://a.example"
    );
    assert_eq!(shown_url("https://a.example/mcp/"), "https://a.example/mcp");
    assert_eq!(
        endpoint("https://u:p@a.example/mcp/?tenant=a#x"),
        "https://a.example/mcp?tenant=a"
    );
    assert_ne!(
        endpoint("https://a.example/mcp?tenant=a"),
        endpoint("https://a.example/mcp?tenant=b")
    );
    assert_eq!(endpoint("https://a.example/mcp/"), "https://a.example/mcp");
    assert_eq!(
        clean_url("https://me:pw@a.example:8443/mcp?key=1"),
        "https://a.example:8443/mcp"
    );
    assert_eq!(clean_url("https://a.example/a@b"), "https://a.example/a@b");
}

#[test]
fn reads_codex_list() {
    let text = r#"[{"name":"linear","enabled":true,"auth_status":"not_logged_in","transport":{"type":"streamable_http"}},
        {"name":"pencil","enabled":true,"auth_status":"unsupported","transport":{"type":"stdio"}},
        {"name":"old","enabled":false,"auth_status":"o_auth","transport":{"type":"streamable_http"}}]"#;
    let config = parse_codex(text).unwrap();
    let rows = codex_rows(&config, Err("timed out"));
    let failed = || Some("live check failed: timed out".to_string());
    assert_eq!(
        rows[0].1,
        row_with("needs_login", true, Some("needs"), failed())
    );
    assert_eq!(
        rows[1].1,
        row_with("no_login", false, Some("none"), failed())
    );
    assert_eq!(rows[2].1, row_with("disabled", true, Some("oauth"), None));
    assert_eq!(camel("not_logged_in"), "notLoggedIn");
    assert_eq!(camel("unsupported"), "unsupported");
}

#[test]
fn reads_codex_health() {
    let config = parse_codex(
        r#"[{"name":"pencil","enabled":true,"auth_status":"unsupported","transport":{"type":"stdio"}},
            {"name":"broken","enabled":true,"auth_status":"unsupported","transport":{"type":"stdio"}},
            {"name":"off","enabled":false,"auth_status":"unsupported","transport":{"type":"stdio"}},
            {"name":"docs","enabled":true,"auth_status":"o_auth","transport":{"type":"streamable_http"}}]"#,
    )
    .unwrap();
    let status: Vec<Value> = serde_json::from_str(
        r#"[{"name":"pencil","authStatus":"unsupported","runtimeStatus":null,"serverInfo":{"name":"pen"},"tools":{"a":{},"b":{}},"toolsError":null},
            {"name":"broken","authStatus":"unsupported","runtimeStatus":null,"serverInfo":null,"tools":{},"toolsError":"spawn failed"},
            {"name":"off","authStatus":"unsupported","runtimeStatus":null,"serverInfo":null,"tools":{}},
            {"name":"docs","authStatus":"notLoggedIn","runtimeStatus":"authenticationRequired","tools":{}},
            {"name":"codex_apps","authStatus":"bearerToken","runtimeStatus":"connected","tools":{"x":{}},"httpOrigin":"https://a.example"}]"#,
    )
    .unwrap();
    let rows = codex_rows(&config, Ok(&status));
    assert_eq!(
        rows[0].1,
        row_with("ok", false, Some("none"), Some("2 tools".into()))
    );
    assert_eq!(
        rows[1].1,
        row_with("failed", false, Some("none"), Some("spawn failed".into()))
    );
    assert_eq!(rows[2].1, row_with("disabled", false, Some("none"), None));
    assert_eq!(
        rows[3].1,
        row_with("needs_login", true, Some("oauth"), None)
    );
    assert_eq!(rows[4].0, "codex_apps");
    assert_eq!(
        rows[4].1,
        row_with("ok", false, Some("token"), Some("1 tool".into()))
    );
}

#[test]
fn measures_the_tool_list_of_each_started_server() {
    let status: Vec<Value> = serde_json::from_str(
        r#"[{"name":"pencil","tools":{"a":{"name":"a","description":"Draw.","inputSchema":{"type":"object"}},"b":{"name":"b"}}},
            {"name":"broken","tools":{},"toolsError":"spawn failed"},
            {"name":"off"}]"#,
    )
    .unwrap();
    let sizes = tool_sizes(&status);
    let a = r#"{"name":"a","description":"Draw.","inputSchema":{"type":"object"}}"#.len();
    let b = r#"{"name":"b"}"#.len();
    assert_eq!(
        sizes["pencil"],
        json!({ "tools": 2, "bytes": a + b, "names": 4 })
    );
    assert_eq!(
        sizes.len(),
        1,
        "a server with no tools has no size: {sizes:?}"
    );
}

#[test]
fn drops_sizes_of_an_old_or_unknown_version() {
    let pencil = json!({ "tools": 2, "bytes": 40, "names": 4 });
    assert!(current_sizes(None).is_empty());
    assert!(current_sizes(Some(json!({ "version": 2, "servers": { "pencil": pencil } }))).is_empty());
    let kept = current_sizes(Some(json!({
        "version": SIZES_VERSION,
        "servers": { "pencil": { "p": pencil }, "half": { "p": { "tools": 1, "bytes": 9 } } },
    })));
    assert_eq!(Value::Object(kept), json!({ "pencil": { "p": pencil } }));
}

#[test]
fn picks_the_size_of_the_stack_server_with_the_same_name() {
    let list = json!({ "name": "github", "transport": { "type": "stdio", "command": "gh-mcp", "args": ["--ro"] } });
    let print = fingerprint(&list);
    assert_eq!(print, fingerprint(&json!({ "command": "gh-mcp", "args": ["--ro"] })));
    assert!(!print.contains("gh-mcp"), "the size file keeps no command or URL text");
    assert_ne!(fingerprint(&json!({ "command": "a", "args": ["b c"] })), fingerprint(&json!({ "command": "a", "args": ["b", "c"] })));
    assert_eq!(fingerprint(&json!({ "type": "http", "url": "https://x/mcp" })), fingerprint(&json!({ "transport": { "url": "https://x/mcp" } })));
    let ours = json!({ "tools": 2, "bytes": 40, "names": 4, "at": 1 });
    let other = json!({ "tools": 9, "bytes": 900, "names": 90, "at": 2 });
    let all = current_sizes(Some(json!({ "version": SIZES_VERSION, "servers": { "github": { print.clone(): ours, "other": other } } })));
    let want = HashMap::from([("github".to_string(), print.clone())]);
    assert_eq!(pick_sizes(&all, &want)["github"], json!({ "tools": 2, "bytes": 40, "names": 4 }));
    assert_eq!(pick_sizes(&all, &HashMap::new())["github"]["tools"], 9);
}

#[test]
fn reads_opencode_list() {
    let text = "\u{1b}[32m✓\u{1b}[0m context7  connected\n\
        │      https://mcp.context7.com/mcp\n\
        ⚠ supabase:supabase  needs authentication\n\
        ✗ broken  failed: spawn ENOENT\n\
        ○ old  disabled\n\
        └  4 server(s)\n";
    let rows = parse_opencode(text);
    let names: Vec<&str> = rows.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["context7", "supabase:supabase", "broken", "old"]);
    assert_eq!(rows[0].1["state"], "ok");
    assert_eq!(rows[1].1["state"], "needs_login");
    assert_eq!(
        rows[2].1,
        row_with("failed", false, None, Some("failed: spawn enoent".into()))
    );
    assert_eq!(rows[3].1["state"], "disabled");
}

#[test]
fn reads_antigravity_list() {
    let text = "NAME  TYPE   STATUS    COMMAND/URL\n\
        fs    stdio  enabled   npx -y fs\n\
        web   http   disabled  https://a.example/mcp\n";
    let rows = parse_antigravity(text);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].1, row("listed", false));
    assert_eq!(rows[1].1, row("disabled", true));
    assert!(parse_antigravity("No MCP servers configured.\n").is_empty());
}

#[test]
fn reads_settings_with_comments() {
    let text = r#"{
        // A comment, with a "quote".
        "servers": {
            "docs": { "type": "http", "url": "https://a.example/mcp", },
            /* off */ "old": { "command": "x", "disabled": true },
            "pen": { "command": "a//b", "args": ["--x",], },
        },
    }"#;
    let value: Value = serde_json::from_str(&strict_json(text)).unwrap();
    assert_eq!(value["servers"]["pen"]["command"], "a//b");
    let dir = std::env::temp_dir().join(format!("whystack-mcp-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("mcp.json");
    std::fs::write(&path, text).unwrap();
    let rows = config_rows(&[dir.join("none.json"), path.clone()], "servers")
        .unwrap()
        .unwrap();
    std::fs::remove_file(&path).unwrap();
    assert_eq!(rows[0], ("docs".to_string(), row("listed", true)));
    assert_eq!(rows[1].1, row("disabled", false));
    assert_eq!(rows[2].1, row("listed", false));
    assert!(
        config_rows(&[dir.join("none.json")], "servers")
            .unwrap()
            .is_none()
    );
}
