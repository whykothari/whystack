use super::*;

fn no_copy(name: &str) -> Result<Value, String> {
    Err(format!("no {name}"))
}

#[test]
fn makes_a_plugin_of_each_new_server() {
    let dir = std::env::temp_dir().join(format!("whystack-roleservers-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    for folder in ["roles/design/design", ".claude-plugin", ".agents/plugins"] {
        fs::create_dir_all(dir.join(folder)).unwrap();
    }
    fs::write(dir.join("roles/design/design/design.toml"), "inherit = [\"notion\"]\n").unwrap();
    for file in [".claude-plugin/marketplace.json", ".agents/plugins/marketplace.json"] {
        fs::write(dir.join(file), "{\"name\": \"m\", \"plugins\": [{\"name\": \"notion\"}]}").unwrap();
    }
    let url = json!({ "type": "http", "url": "https://example.com/mcp" });
    let one = |name: &str, definition: &Value| json!({ "role": "design", "servers": [{ "name": name, "definition": definition, "secrets": { "TOKEN": "s3cr3t" } }] });
    let (files, added) = role_server_plan(&dir, &one("docs", &url), &no_copy).unwrap();
    assert_eq!(added.names, ["docs"]);
    let paths: Vec<&str> = files.iter().map(|(path, _)| path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "plugin-registry/docs/plugin.json",
            "plugin-registry/docs/mcp.json",
            ".claude-plugin/marketplace.json",
            ".agents/plugins/marketplace.json",
            "roles/design/design/design.toml"
        ]
    );
    let mcp: Value = serde_json::from_str(&files[1].1).unwrap();
    assert_eq!(mcp["mcpServers"]["docs"]["type"], "streamable-http");
    let market: Value = serde_json::from_str(&files[2].1).unwrap();
    assert_eq!(market["plugins"][1]["mcpServers"], "./mcp.json");
    assert!(files[4].1.contains("inherit = [\"notion\", \"docs\"]"));
    assert_eq!(added.secrets, [("docs/TOKEN".to_string(), "s3cr3t".to_string())]);
    for (name, definition) in [
        ("notion", url.clone()),
        ("design", url.clone()),
        ("app", json!({ "command": "/Applications/X.app/mcp" })),
        ("leak", json!({ "type": "http", "url": "https://example.com/s3cr3t" })),
    ] {
        assert!(role_server_plan(&dir, &one(name, &definition), &no_copy).is_err(), "{name}");
    }
    assert!(role_server_plan(&dir, &json!({ "role": "design" }), &no_copy).is_err());
    let installed = json!({ "role": "design", "servers": [{ "name": "x", "installed": true }] });
    assert!(role_server_plan(&dir, &installed, &no_copy).is_err());
    let _ = fs::remove_dir_all(&dir);
}
