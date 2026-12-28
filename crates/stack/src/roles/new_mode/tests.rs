use super::*;
use crate::roles::plugin_files;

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
            "plugins/docs/plugin.json",
            "plugins/docs/mcp.json",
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

#[test]
fn adds_servers_to_a_tool() {
    let dir = std::env::temp_dir().join(format!("whystack-toolservers-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("plugins/docs")).unwrap();
    fs::write(
        dir.join("plugins/docs/mcp.json"),
        "{\"mcpServers\": {\"docs\": {\"type\": \"streamable-http\", \"url\": \"https://a.example/mcp\"}}}",
    )
    .unwrap();
    let url = json!({ "type": "http", "url": "https://b.example/mcp" });
    let one = |name: &str| json!({ "tool": "docs", "servers": [{ "name": name, "definition": url, "secrets": { "KEY": "k3y" } }] });
    let (files, secrets) = tool_servers(&dir, &one("more"), &no_copy).unwrap();
    assert_eq!(files[0].0, "plugins/docs/mcp.json");
    let mcp: Value = serde_json::from_str(&files[0].1).unwrap();
    assert_eq!(mcp["mcpServers"]["docs"]["url"], "https://a.example/mcp");
    assert_eq!(mcp["mcpServers"]["more"]["type"], "streamable-http");
    assert_eq!(secrets, [("more/KEY".to_string(), "k3y".to_string())]);
    assert!(tool_servers(&dir, &one("docs"), &no_copy).is_err());
    assert!(tool_servers(&dir, &json!({ "tool": "none", "servers": [] }), &no_copy).is_err());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn makes_a_plugin_with_servers_and_skills() {
    let dir = std::env::temp_dir().join(format!("whystack-newplugin-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    for folder in [".claude-plugin", ".agents/plugins", "skills/notes/references"] {
        fs::create_dir_all(dir.join(folder)).unwrap();
    }
    for file in [".claude-plugin/marketplace.json", ".agents/plugins/marketplace.json"] {
        fs::write(dir.join(file), "{\"name\": \"m\", \"plugins\": [{\"name\": \"notion\"}]}").unwrap();
    }
    fs::write(dir.join("skills/notes/SKILL.md"), "---\nname: notes\n---\n").unwrap();
    fs::write(dir.join("skills/notes/references/a.md"), "a\n").unwrap();
    let url = json!({ "type": "http", "url": "https://a.example/mcp" });
    let body = |skills: Value| json!({ "name": "docs", "description": "Docs.", "skills": skills, "servers": [{ "name": "docs", "definition": url, "secrets": { "KEY": "k3y" } }] });
    let (files, secrets) = plugin_files(&dir, &body(json!(["notes"])), &no_copy).unwrap();
    let paths: Vec<&str> = files.iter().map(|(p, _)| p.as_str()).collect();
    for path in [
        "plugins/docs/plugin.json",
        "plugins/docs/mcp.json",
        "plugins/docs/skills/docs/SKILL.md",
        "plugins/docs/skills/notes/SKILL.md",
        "plugins/docs/skills/notes/references/a.md",
        ".claude-plugin/marketplace.json",
        ".agents/plugins/marketplace.json",
    ] {
        assert!(paths.contains(&path), "{path}");
    }
    let mcp: Value = serde_json::from_str(&files[1].1).unwrap();
    assert_eq!(mcp["mcpServers"]["docs"]["type"], "streamable-http");
    assert_eq!(secrets, [("docs/KEY".to_string(), "k3y".to_string())]);
    assert!(plugin_files(&dir, &body(json!(["none"])), &no_copy).is_err());
    assert!(plugin_files(&dir, &body(json!(["docs"])), &no_copy).is_err());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn says_why_it_cannot_keep_a_secret() {
    let refused = whystack_base::secret_store::REFUSED;
    let said = keep_secrets(&vec![("kept".into(), "x".into()), (refused.into(), "x".into())]);
    assert_eq!(said, [format!("cannot keep the secret {refused}: the store refuses this account")]);
}
