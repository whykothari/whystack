use super::*;

fn no_copy(name: &str) -> Result<Value, String> {
    Err(format!("no {name}"))
}

#[test]
fn adds_new_and_registry_servers_to_a_mode() {
    let dir = std::env::temp_dir().join(format!("whystack-roleservers-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("roles/design/design")).unwrap();
    fs::create_dir_all(dir.join("mcp-registry")).unwrap();
    fs::write(dir.join("roles/design/design/design.toml"), "mcp = [\"old\"]\n").unwrap();
    fs::write(dir.join("mcp-registry/notion.json"), "{}").unwrap();
    let url = json!({ "type": "streamable-http", "url": "https://example.com/mcp" });
    let body = json!({
        "role": "design",
        "names": ["notion", "notion"],
        "servers": [{ "name": "docs", "definition": url, "secrets": { "TOKEN": "s3cr3t" } }],
    });
    let (files, list, secrets) = role_server_plan(&dir, &body, &no_copy).unwrap();
    assert_eq!(list, ["old", "notion", "docs"]);
    assert_eq!(files[0].0, "mcp-registry/docs.json");
    assert_eq!(files[1].0, "roles/design/design/design.toml");
    assert!(files[1].1.contains("docs"));
    assert_eq!(secrets, [("docs/TOKEN".to_string(), "s3cr3t".to_string())]);
    assert!(role_server_plan(&dir, &json!({ "role": "design" }), &no_copy).is_err());
    assert!(role_server_plan(&dir, &json!({ "role": "design", "names": ["pr"] }), &no_copy).is_err());
    assert!(role_server_plan(&dir, &json!({ "role": "design", "names": ["../notion"] }), &no_copy).is_err());
    let taken = json!({ "role": "design", "servers": [{ "name": "notion", "definition": url }] });
    assert!(role_server_plan(&dir, &taken, &no_copy).is_err());
    let installed = json!({ "role": "design", "servers": [{ "name": "x", "installed": true }] });
    assert!(role_server_plan(&dir, &installed, &no_copy).is_err());
    assert!(role_server_plan(&dir, &json!({ "role": "none", "names": ["notion"] }), &no_copy).is_err());
    let _ = fs::remove_dir_all(&dir);
}
