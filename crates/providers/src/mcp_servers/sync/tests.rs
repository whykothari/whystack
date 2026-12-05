use super::*;

pub fn server(value: Value) -> Server {
    value.as_object().cloned().unwrap()
}

#[test]
pub fn copies_stdio_both_ways() {
    let claude = from_claude(&json!({ "command": "npx", "args": ["-y", "@shopify/dev-mcp@latest"], "env": { "A": "1" } })).unwrap();
    assert_eq!(
        to_codex("shop", &claude).unwrap(),
        [
            "mcp",
            "add",
            "shop",
            "--env",
            "A=1",
            "--",
            "npx",
            "-y",
            "@shopify/dev-mcp@latest"
        ]
    );
    let codex = from_codex(&json!({ "transport": { "type": "stdio", "command": "uvx", "args": ["blender-mcp"], "env": null, "env_vars": [], "cwd": null } })).unwrap();
    assert_eq!(
        to_claude(&codex).unwrap(),
        json!({ "type": "stdio", "command": "uvx", "args": ["blender-mcp"] })
    );
}

#[test]
pub fn copies_http_with_a_token_variable() {
    let codex = from_codex(&json!({ "transport": { "type": "streamable_http", "url": "https://a.example/mcp", "bearer_token_env_var": "TOKEN" } })).unwrap();
    let claude = to_claude(&codex).unwrap();
    assert_eq!(claude["headers"]["Authorization"], "Bearer ${TOKEN}");
    let back = from_claude(&claude).unwrap();
    assert_eq!(
        to_codex("a", &back).unwrap(),
        [
            "mcp",
            "add",
            "a",
            "--url",
            "https://a.example/mcp",
            "--bearer-token-env-var",
            "TOKEN"
        ]
    );
    let stacked =
        from_stack(&json!({ "type": "streamable-http", "url": "https://b.example/mcp" })).unwrap();
    assert_eq!(
        to_claude(&stacked).unwrap(),
        json!({ "type": "http", "url": "https://b.example/mcp" })
    );
}

#[test]
pub fn matches_a_connector_to_its_stack_tool() {
    let stacked = vec![(
        "figma".to_string(),
        server(json!({ "type": "http", "url": "https://mcp.figma.com/mcp/" })),
        "tools/figma".to_string(),
    )];
    let mut servers = vec![
        (
            "claude.ai Figma".to_string(),
            server(
                json!({ "claude": { "state": "needs_login", "url": "https://mcp.figma.com/mcp", "endpoint": "https://mcp.figma.com/mcp" } }),
            ),
        ),
        (
            "figma".to_string(),
            server(json!({ "claude": { "state": "off", "on": false, "switch": true } })),
        ),
    ];
    let mut switches = HashSet::from([("claude".to_string(), "figma".to_string())]);
    match_connectors(&mut servers, &stacked, &[], &mut switches);
    assert_eq!(servers[0].1["stack"], "tools/figma");
    assert_eq!(servers[1].1["claude"]["switch"], false);
    assert_eq!(
        servers[1].1["claude"]["why"],
        "Claude has it as claude.ai Figma"
    );
    assert!(switches.is_empty());
    let stacked = vec![(
        "team-a".to_string(),
        server(json!({ "type": "http", "url": "https://a.example/team-a/mcp" })),
        "tools/team-a".to_string(),
    )];
    let mut servers = vec![(
        "team-b".to_string(),
        server(
            json!({ "claude": { "state": "ok", "url": "https://a.example", "endpoint": "https://a.example/team-b/mcp" } }),
        ),
    )];
    match_connectors(&mut servers, &stacked, &[], &mut HashSet::new());
    assert!(servers[0].1.get("stack").is_none());
}

#[test]
pub fn knows_servers_that_an_app_runs() {
    let pencil = server(json!({ "type": "http", "url": "http://localhost:3845/mcp" }));
    assert!(app_managed(&pencil));
    let v6 = server(json!({ "type": "http", "url": "http://[::1]:9000/mcp" }));
    assert!(app_managed(&v6));
    let bundle = server(
        json!({ "type": "stdio", "command": "/Applications/Rhino 8.app/Contents/Resources/mcp" }),
    );
    assert!(app_managed(&bundle));
    let remote = server(json!({ "type": "http", "url": "https://localhost.example.com/mcp" }));
    assert!(!app_managed(&remote));
    let npx = server(json!({ "type": "stdio", "command": "npx" }));
    assert!(!app_managed(&npx));
}

#[test]
pub fn keeps_secrets_out_of_the_copy() {
    let mut copy = from_claude_own(&json!({
        "type": "http",
        "url": "https://a.example/mcp",
        "headers": { "Authorization": "Bearer abc", "X-Var": "${KEY}" },
        "oauth": { "clientId": "id", "callbackPort": 8123 }
    }))
    .unwrap();
    let found = take_secrets(&mut copy);
    assert_eq!(found["headers"]["Authorization"], "Bearer abc");
    assert!(found["headers"].get("X-Var").is_none());
    let text = Value::Object(copy.clone()).to_string();
    assert!(!text.contains("abc"));
    assert_eq!(copy["definition"]["headers"]["X-Var"], "${KEY}");
    copy.insert("secrets".into(), json!({ "headers": ["Authorization"] }));
    copy.insert("kept".into(), json!(false));
    assert!(can_add("claude", "a", &copy).is_err());
    assert!(restore("claude", "a", copy).is_err());
}

#[test]
pub fn keeps_arguments_and_url_queries_out_of_the_copy() {
    let mut copy =
        from_claude_own(&json!({ "command": "npx", "args": ["x-mcp", "--api-key", "k1"] }))
            .unwrap();
    let found = take_secrets(&mut copy);
    assert_eq!(found["args"], json!(["x-mcp", "--api-key", "k1"]));
    assert_eq!(copy["args"], json!([]));
    assert_eq!(copy["definition"]["args"], json!([]));
    let mut remote =
        from_claude_own(&json!({ "type": "http", "url": "https://a.example/mcp?key=k2" })).unwrap();
    let found = take_secrets(&mut remote);
    assert_eq!(found["url"], "https://a.example/mcp?key=k2");
    assert_eq!(remote["url"], "https://a.example");
    assert!(!Value::Object(remote).to_string().contains("k2"));
}

#[test]
pub fn offers_off_only_when_the_page_can_add_it_back() {
    let check = |agent: &str, value: &Value| {
        off_blocker(agent, "a", value.as_object().unwrap(), Some(value))
    };
    let plain = json!({ "type": "stdio", "command": "npx" });
    assert!(check("claude", &plain).is_none());
    assert!(off_blocker("claude", "a", plain.as_object().unwrap(), None).is_some());
    let pencil = json!({ "type": "http", "url": "http://localhost:3845/mcp" });
    assert!(check("claude", &pencil).is_some());
    assert!(check("codex", &pencil).is_some());
    let lost =
        json!({ "type": "stdio", "command": "x", "secrets": { "args": true }, "kept": false });
    assert!(check("claude", &lost).is_some());
}

#[test]
pub fn keeps_only_pure_references_on_disk() {
    assert!(only_reference("${TOKEN}"));
    assert!(only_reference("Bearer ${TOKEN}"));
    assert!(only_reference("${input:key}"));
    assert!(!only_reference("${TENANT}-sk-live-123"));
    assert!(!only_reference("Bearer ${A} x"));
    assert!(!only_reference("${A:-secret default}"));
    assert!(!only_reference("Bearer ${API_KEY:-saved-token}"));
    assert!(!only_reference("${1A}"));
    assert!(only_reference("${_A1}"));
    let mut mixed =
        server(json!({ "type": "stdio", "command": "x", "env": { "K": "${T}:sk123" } }));
    assert_eq!(take_secrets(&mut mixed)["env"]["K"], "${T}:sk123");
}

#[test]
pub fn keeps_a_signed_in_server_on() {
    let live = server(json!({ "type": "http", "url": "https://a.example/mcp" }));
    assert!(may_be_signed_in(&live));
    assert!(off_blocker("claude", "a", &live, None).is_some_and(|w| w.contains("sign-in")));
    let token = server(
        json!({ "type": "http", "url": "https://a.example/mcp", "headers": { "Authorization": "Bearer ${T}" } }),
    );
    assert!(!may_be_signed_in(&token));
    let key = server(
        json!({ "type": "sse", "url": "https://a.example/sse", "headers": { "X-API-Key": "" } }),
    );
    assert!(may_be_signed_in(&key));
    for name in [
        "X-Auth-Region",
        "X-Author",
        "X-Tokenizer",
        "X-Trace-Token",
        "X-Correlation-Token",
        "Proxy-Authorization",
        "PRIVATE-TOKEN",
    ] {
        let other = server(
            json!({ "type": "http", "url": "https://a.example/mcp", "headers": { name: "x" } }),
        );
        assert!(may_be_signed_in(&other), "{name}");
    }
    let stdio = server(json!({ "type": "stdio", "command": "x" }));
    assert!(!may_be_signed_in(&stdio));
}

#[test]
pub fn keeps_the_oauth_server_url_out_of_the_copy() {
    let mut live = server(json!({ "type": "http", "url": "https://a.example/mcp",
        "definition": { "type": "http", "url": "https://a.example/mcp",
            "oauth": { "clientId": "c", "authServerMetadataUrl": "https://id.example/t/abc123/.well-known?key=k" } } }));
    let found = take_secrets(&mut live);
    assert_eq!(
        found["oauth"]["authServerMetadataUrl"],
        "https://id.example/t/abc123/.well-known?key=k"
    );
    assert_eq!(
        live["definition"]["oauth"]["authServerMetadataUrl"],
        "https://id.example"
    );
    assert_eq!(live["definition"]["oauth"]["clientId"], "c");
}

#[test]
pub fn refuses_on_when_the_item_lacks_a_secret() {
    whystack_base::secret_store::set(
        SECRETS,
        "test-agent/partial",
        &json!({ "env": { "A": "1" } }).to_string(),
    )
    .unwrap();
    let copy = server(
        json!({ "type": "stdio", "command": "x", "env": { "A": "", "B": "" },
        "secrets": { "env": ["A", "B"] }, "kept": true }),
    );
    let err = restore("test-agent", "partial", copy.clone()).unwrap_err();
    assert!(err.contains("env B"), "{err}");
    whystack_base::secret_store::set(
        SECRETS,
        "test-agent/partial",
        &json!({ "env": { "A": "1", "B": "2" } }).to_string(),
    )
    .unwrap();
    let back = restore("test-agent", "partial", copy).unwrap();
    assert_eq!(back["env"], json!({ "A": "1", "B": "2" }));
}

#[test]
pub fn refuses_a_long_definition_on_stdin() {
    let long = "x".repeat(MAX_STDIN + 1);
    assert!(run_with_input(&mut Spec::new("/usr/bin/true"), &long).is_err());
    assert_eq!(
        run_with_input(&mut Spec::new("/usr/bin/false"), "{}"),
        Ok(false)
    );
}

#[test]
pub fn keeps_secrets_out_of_arguments() {
    assert_eq!(
        argv_risk(&json!({ "type": "http", "url": "https://a.example/mcp" })),
        None
    );
    assert!(
        argv_risk(&json!({ "type": "stdio", "command": "x", "env": { "K": "sk-1" } })).is_some()
    );
    assert!(
        argv_risk(
            &json!({ "type": "http", "url": "https://a.example/mcp", "headers": { "X": "1" } })
        )
        .is_some()
    );
    assert!(
        argv_risk(&json!({ "type": "stdio", "command": "x", "args": ["--key", "k"] })).is_some()
    );
    assert!(argv_risk(&json!({ "type": "http", "url": "https://a.example/mcp?key=1" })).is_some());
    assert_eq!(
        argv_risk(&json!({ "type": "stdio", "command": "x", "args": [], "env": {} })),
        None
    );
    assert!(
        argv_risk(
            &json!({ "type": "http", "url": "https://a.example/mcp", "headersHelper": "echo k" })
        )
        .is_some()
    );
    assert!(
        argv_risk(&json!({ "type": "http", "url": "https://a.example/mcp", "oauth": {} }))
            .is_some()
    );
    let mut helper = server(
        json!({ "type": "http", "url": "https://a.example/mcp", "headersHelper": "printf 'Authorization: k'" }),
    );
    assert_eq!(
        take_secrets(&mut helper)["headersHelper"],
        "printf 'Authorization: k'"
    );
    assert_eq!(helper["headersHelper"], "");
}

#[test]
pub fn checks_the_keychain_item_before_off() {
    let live =
        server(json!({ "type": "stdio", "command": "x", "args": ["a"], "env": { "K": "1" } }));
    whystack_base::secret_store::set(
        SECRETS,
        "test-agent/held",
        &json!({ "env": { "K": "old" }, "args": ["a"] }).to_string(),
    )
    .unwrap();
    assert!(keychain_holds("test-agent", "held", &live));
    let item: Value =
        serde_json::from_str(&whystack_base::secret_store::get(SECRETS, "test-agent/held").unwrap()).unwrap();
    assert_eq!(item["env"]["K"], "1");
    let want = take_secrets(&mut live.clone());
    assert!(holds(&item, &want));
    assert!(!holds(
        &json!({ "env": { "K": "2" }, "args": ["a"] }),
        &want
    ));
    assert!(!holds(&json!({ "env": { "K": "1" } }), &want));
    let plain = server(json!({ "type": "http", "url": "https://a.example/mcp" }));
    assert!(keychain_holds("test-agent", "none", &plain));
}

#[test]
pub fn keeps_an_unmarked_copy_whole_without_a_keychain() {
    let copy = server(json!({ "type": "stdio", "command": "x", "env": { "K": "sk-1" } }));
    let account = "test-agent/unmarked";
    set_keychain_save_failed(true);
    STORED
        .lock()
        .unwrap()
        .get_or_insert_with(HashMap::new)
        .remove(account);
    let out = redact_stored("test-agent", "unmarked", copy.clone());
    set_keychain_save_failed(false);
    assert_eq!(out, copy);
}
