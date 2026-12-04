use super::*;

#[test]
fn reads_frontmatter() {
    let text = "---\nname: x\ndescription:  hi\n---\nname: y\n";
    assert_eq!(frontmatter(text, "name"), "x");
    assert_eq!(frontmatter(text, "description"), "hi");
    assert_eq!(frontmatter("name: x", "name"), "");
}

#[test]
fn finds_local_links() {
    let text = "[a](b.md) [c](https://x) [d](e.md#top) [f](#here)";
    assert_eq!(md_links(text), ["b.md", "e.md"]);
}

#[test]
fn knows_a_domain() {
    for good in ["github.com", "*.github.com", "localhost:8080", "a"] {
        assert!(is_domain(good), "{good}");
    }
    for bad in ["-a.com", "a..com", "https://a.com", "a.com:123456", "a b"] {
        assert!(!is_domain(bad), "{bad}");
    }
}

#[test]
fn knows_an_mcp_url() {
    assert!(is_mcp_url("https://mcp.example.com/sse"));
    assert!(is_mcp_url("http://127.0.0.1:8080"));
    assert!(!is_mcp_url("https://xn--80ak6aa92e.com"));
    assert!(!is_mcp_url("ftp://a.com"));
    assert!(!is_mcp_url("https://a.com:99999"));
    assert!(!is_mcp_url("https://a.com/#x"));
}

#[test]
fn checks_servers() {
    assert!(server_ok(
        "a",
        &json!({ "type": "stdio", "command": "npx", "args": ["x"] })
    ));
    assert!(!server_ok(
        "a",
        &json!({ "type": "stdio", "command": "/bin/x" })
    ));
    assert!(!server_ok(
        "a",
        &json!({ "type": "stdio", "command": "x", "args": ["${PLUGIN_ROOT}/a"] })
    ));
    assert!(server_ok(
        "a",
        &json!({ "type": "streamable-http", "url": "https://a.com/mcp" })
    ));
    assert!(!server_ok(
        "__proto__",
        &json!({ "type": "streamable-http", "url": "https://a.com" })
    ));
}

#[test]
fn merges_like_jq() {
    let a = json!({ "a": { "b": 1, "c": 2 }, "d": 1 });
    let b = json!({ "a": { "b": null }, "d": { "e": 1 } });
    assert_eq!(
        jq_merge(&a, &b),
        json!({ "a": { "b": null, "c": 2 }, "d": { "e": 1 } })
    );
    assert_eq!(
        strip(&json!({ "a": null, "b": {}, "c": { "d": null }, "e": 1 })),
        json!({ "b": {}, "e": 1 })
    );
}

#[test]
fn turns_stack_toml_into_prefs() {
    let stack = json!({ "ui": { "theme": "auto", "reduced_motion": true }, "privacy": { "share": false },
        "skills": { "off": ["x"] }, "network": { "allow": ["a.com"], "local": true } });
    let claude = prefs_from(&stack, "claude");
    assert_eq!(claude["theme"], "auto");
    assert_eq!(claude["skillOverrides"], json!({ "x": "off" }));
    assert_eq!(
        claude["sandbox"]["network"]["allowedDomains"],
        json!(["a.com"])
    );
    assert_eq!(claude["env"]["DISABLE_TELEMETRY"], "1");
    let codex = prefs_from(&stack, "codex");
    assert_eq!(codex["desktop"]["appearanceTheme"], "system");
    assert_eq!(codex["desktop"]["reduced-motion-preference"], "on");
    assert_eq!(
        codex["features"]["network_proxy"]["domains"],
        json!({ "a.com": "allow" })
    );
    assert_eq!(
        codex["skills"]["config"],
        json!([{ "name": "x", "enabled": false }])
    );
    assert_eq!(codex["analytics"]["enabled"], false);
}

#[test]
fn spots_a_gone_command() {
    assert!(names_gone_command("run whystack use engineering"));
    assert!(names_gone_command("whystack sync <x>"));
    assert!(!names_gone_command("whystack use"));
    assert!(!names_gone_command("whystack mode engineering"));
}

#[test]
fn reads_the_type_from_plugin_json_then_the_folder() {
    let dir = std::env::temp_dir().join(format!("whystack-type-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("roles/x")).unwrap();
    fs::create_dir_all(dir.join("mods/y/.claude-plugin")).unwrap();
    fs::create_dir_all(dir.join("tools/z")).unwrap();
    let typed = |t: &str| json!({ "extensions": { "com.whykothari.whystack": { "plugin-type": t } } }).to_string();
    fs::write(dir.join("roles/x/plugin.json"), typed("tool")).unwrap();
    fs::write(dir.join("mods/y/.claude-plugin/plugin.json"), typed("mod")).unwrap();
    fs::write(dir.join("tools/z/plugin.json"), typed("other")).unwrap();
    assert_eq!(plugin_type(&dir, &json!({ "source": "./roles/x" })), "tool");
    assert_eq!(plugin_type(&dir, &json!({ "source": { "path": "./mods/y" } })), "mod");
    assert_eq!(plugin_type(&dir, &json!({ "source": "./tools/z" })), "tool");
    assert_eq!(plugin_type(&dir, &json!({ "source": "./roles/none" })), "role");
    assert_eq!(plugin_type(&dir, &json!({ "source": "./other/w" })), "");
    fs::remove_dir_all(&dir).unwrap();
}
