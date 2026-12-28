use super::tests::*;
use super::*;

#[test]
pub fn keeps_a_secret_in_the_keychain() {
    let live = server(json!({ "type": "stdio", "command": "x", "env": { "K": "sk-2" } }));
    set_keychain_save_failed(None);
    let copy = redact("test-agent", "moved", live, None);
    assert_eq!(copy["env"]["K"], json!(""));
    assert_eq!(copy["kept"], json!(true));
}

#[test]
pub fn says_why_a_secret_was_not_kept() {
    let live = server(json!({ "type": "stdio", "command": "x", "env": { "K": "sk-3" } }));
    set_keychain_save_failed(Some("the store is old".into()));
    let copy = redact("test-agent", "unkept", live, None);
    set_keychain_save_failed(None);
    assert_eq!(copy["kept"], json!(false));
    assert!(can_add("claude", "unkept", &copy).unwrap_err().contains("the store is old"));
}

#[test]
pub fn joins_a_new_secret_to_the_saved_item() {
    let joined = join_secrets(
        server(json!({ "args": ["--key", "k1"], "env": { "A": "a1" } })),
        server(json!({ "env": { "K": "${A:-fallback}" } })),
    );
    assert_eq!(joined["args"], json!(["--key", "k1"]));
    assert_eq!(joined["env"], json!({ "A": "a1", "K": "${A:-fallback}" }));
}

#[test]
pub fn tells_a_plugin_server_from_your_own() {
    let tables: toml::Table = toml::from_str("[figma]\nurl = \"https://my.example/mcp\"\n").unwrap();
    let mine = json!({ "type": "http", "url": "https://my.example/mcp" });
    let plugin = json!({ "type": "http", "url": "https://mcp.figma.com/mcp" });
    assert!(codex_owns(tables.get("figma"), &mine));
    assert!(!codex_owns(tables.get("figma"), &plugin));
    assert!(!codex_owns(None, &mine));
}

#[test]
pub fn moves_a_url_with_a_token_in_its_path() {
    use crate::mcp_servers::disk_url;
    assert_eq!(disk_url("https://a.example/team"), "https://a.example");
    assert_eq!(disk_url("https://a.example/mcp/"), "https://a.example/mcp/");
    assert_eq!(disk_url("https://a.example"), "https://a.example");
    assert_eq!(disk_url("https://a.example/mcp"), "https://a.example/mcp");
    assert_eq!(disk_url("https://a.example/v1/sse"), "https://a.example/v1/sse");
    assert_eq!(disk_url("https://a.example/mcp/AbC9xYz123LongToken"), "https://a.example");
    assert_eq!(disk_url("https://a.example/mcp/0123456789"), "https://a.example");
    assert_eq!(disk_url("https://u:p@a.example/mcp"), "https://a.example");
    assert_eq!(claude_version("2.1.329 (Claude Code)"), [2, 1, 329]);
    assert!([2, 1, 300].as_slice() < CLAUDE_STDIN.as_slice());
    assert!(child_session(Some("1".into())).is_err());
    assert!(child_session(None).is_ok());
}

#[test]
pub fn writes_a_codex_table() {
    let stdio = server(json!({ "type": "stdio", "command": "npx", "args": ["-y", "x"], "env": { "K": "a\"b" } }));
    let text = codex_table("shop", &stdio).unwrap();
    let parsed: toml::Table = toml::from_str(&text).unwrap();
    let table = &parsed["mcp_servers"]["shop"];
    assert_eq!(table["command"].as_str(), Some("npx"));
    assert_eq!(table["env"]["K"].as_str(), Some("a\"b"));
    let http = server(json!({ "type": "http", "url": "https://a.example/mcp", "bearerTokenEnvVar": "T" }));
    let parsed: toml::Table = toml::from_str(&codex_table("a", &http).unwrap()).unwrap();
    assert_eq!(parsed["mcp_servers"]["a"]["bearer_token_env_var"].as_str(), Some("T"));
}

#[test]
pub fn keeps_url_passwords_out_of_the_copy() {
    let mut remote = from_claude_own(&json!({ "type": "http", "url": "https://me:pw9@a.example/mcp" })).unwrap();
    let found = take_secrets(&mut remote);
    assert_eq!(found["url"], "https://me:pw9@a.example/mcp");
    assert!(!Value::Object(remote).to_string().contains("pw9"));
}

#[test]
pub fn leaves_on_a_claude_server_with_its_own_oauth_client() {
    let live =
        from_claude_own(&json!({ "type": "http", "url": "https://a.example/mcp", "oauth": { "clientId": "c" } }))
            .unwrap();
    let copy = Value::Object(live.clone());
    assert!(off_blocker("claude", "a", &live, Some(&copy)).is_some());
    let codex = server(json!({ "type": "stdio", "command": "x", "cwd": "/a" }));
    assert!(off_blocker("codex", "a", &codex, None).is_none());
}

#[test]
pub fn restores_the_whole_claude_definition() {
    let def =
        json!({ "type": "http", "url": "https://a.example/mcp", "oauth": { "clientId": "id", "callbackPort": 8123 } });
    let copy = from_claude_own(&def).unwrap();
    assert_eq!(to_claude(&copy).unwrap(), def);
}

#[test]
pub fn refuses_what_cannot_copy() {
    let app = server(json!({ "type": "stdio", "command": "x", "cwd": "." }));
    assert!(to_claude(&app).is_err());
    let vars = server(json!({ "type": "stdio", "command": "x", "envVars": ["HOME"] }));
    assert!(codex_table("x", &vars).is_err());
    let header = server(json!({ "type": "http", "url": "https://a.example", "headers": { "X-Key": "1" } }));
    assert!(codex_table("x", &header).is_err());
    let sse = server(json!({ "type": "sse", "url": "https://a.example" }));
    assert!(codex_table("x", &sse).is_err());
    let expand = server(json!({ "type": "stdio", "command": "x", "env": { "K": "${K}" } }));
    assert!(codex_table("x", &expand).is_err());
    let input = server(json!({ "type": "stdio", "command": "x", "env": { "K": "${input:key}" } }));
    assert!(to_claude(&input).is_err());
}
