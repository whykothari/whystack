use super::*;
use std::fs;
use std::os::unix::fs::symlink;

#[test]
fn keeps_safe_fields() {
    let registry = json!({ "agents": [
        { "id": "muse-code", "name": "Muse Code", "version": "1.4.24", "authors": ["Meta"],
          "website": "javascript:alert(1)",
          "distribution": { "binary": {} } },
        { "id": "../bad", "name": "Bad" }
    ]});
    let agents = slim(&registry);
    assert_eq!(agents.len(), 1);
    assert_eq!(agents[0]["provider"], "muse");
    assert_eq!(agents[0]["website"], Value::Null);
    assert_eq!(agents[0]["distribution"], json!(["binary"]));
}

#[test]
fn company_names() {
    for (author, expected) in [
        ("openai, Inc. <contact>", "OpenAI"),
        ("ANTHROPIC PBC", "Anthropic"),
        ("Example Co., Ltd.", "Example"),
        ("xai LLC", "xAI"),
        ("", "Tool"),
    ] {
        assert_eq!(company(&[author.into(), "Other".into()], "Tool"), expected);
    }
}

fn entry(dist: Value) -> Value {
    slim(&json!({"agents":[{"id":"example", "distribution":dist}]})).remove(0)
}

#[test]
fn rejects_untrusted_packages() {
    for spec in ["-g", "a b", "a;sh", "a/../b", "@org/pkg@--arg", "git+https://example.org", "@org/../cmd", "pkg@"] {
        assert!(command(&entry(json!({"npx":{"package":spec},"uvx":{"package":spec}}))).is_none());
    }
}

#[test]
fn installs_with_npm_then_uv_and_never_a_download() {
    let binary = json!({(PLATFORM):{"archive":"https://example.org/a.tar.gz","cmd":"./bin/tool"}});
    let mut agent = entry(json!({"npx":{"package":"@tools/example@1.2.3"}, "uvx":{"package":"tool==1.2"},
        "binary":binary}));
    assert_eq!(command(&agent).unwrap(), ["npm", "install", "-g", "@tools/example@1.2.3"]);
    agent["npx"] = Value::Null;
    assert_eq!(command(&agent).unwrap(), ["uv", "tool", "install", "tool==1.2"]);
    for (id, installs) in [("muse-code", true), ("claude-acp", false)] {
        agent["id"] = json!(id);
        assert_eq!(command(&agent).is_some(), installs);
    }
    agent = entry(json!({"binary":binary}));
    assert_eq!(agent["bin"], "tool");
    assert!(command(&agent).is_none());
}

#[test]
fn installed_rows_ignore_duplicate_paths_and_known_agents() {
    let dir = std::env::temp_dir().join(format!("whystack-acp-scan-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let scan = found::Scan { npm: Some(dir.join("npm")), dirs: vec![dir.join("bin")] };
    save(&dir.join("npm/@tools/demo/package.json"), r#"{"version":"1.2.3"}"#).unwrap();
    for name in ["tool", "claude", "run"] {
        save(&dir.join("bin").join(name), "demo").unwrap();
    }
    symlink(dir.join("bin/tool"), dir.join("bin/alias")).unwrap();
    let agents = slim(&json!({"agents":[
        {"id":"demo","distribution":{"npx":{"package":"@tools/demo@latest"}}},
        {"id":"local","distribution":{"binary":{(PLATFORM):{"archive":"https://example.org/archive.zip","cmd":"sub/run"}}}},
        {"id":"tool"}, {"id":"alias"}, {"id":"absent"}, {"id":"claude"},
        {"id":"muse-code","distribution":{"npx":{"package":"@tools/demo"}}}
    ]}));
    let mut response = json!({"agents": agents});
    describe(&mut response, &scan);
    let rows = scan.rows(&agents);
    fs::remove_dir_all(&dir).unwrap();
    let entries = &response["agents"];
    assert_eq!(entries[0]["installed"], true);
    assert_eq!(entries[0]["install"], "npm install -g @tools/demo@latest");
    assert!(entries[0].get("npx").is_none());
    assert_eq!(entries[1]["installed"], true);
    assert!(entries[1]["install"].is_null());
    assert_eq!(entries[4]["installed"], false);
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0]["version"], "1.2.3");
    assert_eq!(rows[1]["id"], "acp-local");
    assert_eq!(rows[2]["kind"], "registry");
    assert!(rows[2]["version"].is_null());
    let read = json!({"companies":[{"products": rows}]});
    assert!(crate::agents::connected_agents::found_ids(&read).is_empty());
}
