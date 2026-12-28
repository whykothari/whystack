use super::*;
use crate::mcp_servers::sync::{off_blocker, redact, restore, to_claude};

const AGENTS: [&str; 7] = ["antigravity", "copilot", "vscode", "cursor", "grok", "opencode", "pi"];

fn server(value: Value) -> Server {
    value.as_object().cloned().unwrap()
}

#[test]
fn converts_each_shape_both_ways() {
    let stdio = json!({ "type": "stdio", "command": "npx", "args": ["-y", "docs"], "env": { "MODE": "ro" } });
    let http = json!({ "type": "http", "url": "https://a.example/mcp", "headers": { "X-Team": "core" } });
    for agent in AGENTS {
        for want in [&stdio, &http] {
            let raw = to_file(agent, &server(want.clone())).unwrap();
            let back = from_file(agent, &raw).unwrap();
            assert_eq!(&to_claude(&back).unwrap(), want, "{agent}");
            assert_eq!(to_file(agent, &back).unwrap(), raw, "{agent}");
        }
    }
}

#[test]
fn writes_the_shape_of_each_agent() {
    let http = server(json!({ "type": "http", "url": "https://a.example/mcp", "bearerTokenEnvVar": "TOKEN" }));
    let write = |agent| to_file(agent, &http);
    let url = "https://a.example/mcp";
    assert_eq!(
        write("opencode").unwrap(),
        json!({ "type": "remote", "url": url, "headers": { "Authorization": "Bearer {env:TOKEN}" } })
    );
    assert_eq!(write("cursor").unwrap(), json!({ "url": url, "headers": { "Authorization": "Bearer ${env:TOKEN}" } }));
    assert_eq!(write("vscode").unwrap()["headers"]["Authorization"], "Bearer ${env:TOKEN}");
    assert_eq!(write("pi").unwrap(), json!({ "url": url, "headers": { "Authorization": "Bearer ${TOKEN}" } }));
    assert_eq!(write("copilot").unwrap()["tools"], json!(["*"]));
    assert!(write("antigravity").unwrap_err().contains("environment variables"));
    let stdio = server(json!({ "type": "stdio", "command": "npx", "args": ["-y"], "env": {} }));
    assert_eq!(to_file("opencode", &stdio).unwrap()["command"], json!(["npx", "-y"]));
    let sse = server(json!({ "type": "sse", "url": url }));
    assert!(to_file("pi", &sse).is_err());
}

#[test]
fn keeps_settings_of_one_agent_out_of_the_others() {
    for (agent, raw) in [
        ("pi", json!({ "url": "https://a.example/mcp", "auth": { "provider": "x" } })),
        ("pi", json!({ "url": "https://a.example/mcp", "headers": { "Authorization": "!token" } })),
        ("grok", json!({ "url": "https://a.example/mcp", "bearer_token_file": "~/t" })),
        ("cursor", json!({ "command": "x", "envFile": "~/x" })),
        ("opencode", json!({ "type": "remote", "url": "https://a.example/mcp", "headers": { "K": "{file:~/k}" } })),
    ] {
        let read = from_file(agent, &raw).unwrap();
        assert!(to_file("copilot", &read).is_err(), "{agent}");
        assert!(to_claude(&read).is_err(), "{agent}");
    }
    let pi = server(json!({ "type": "stdio", "command": "x", "env": { "K": "!id" } }));
    assert!(to_file("pi", &pi).is_err());
}

#[test]
fn a_removed_server_comes_back_from_the_secret_store() {
    let raw = json!({ "command": "npx", "args": ["--key", "k9"], "env": { "K": "sk-9" }, "envFile": "~/x" });
    for agent in ["cursor", "vscode"] {
        let live = from_file(agent, &raw).unwrap();
        let copy = redact(agent, "native-test", live.clone(), None);
        let text = Value::Object(copy.clone()).to_string();
        assert!(!text.contains("sk-9") && !text.contains("k9"), "{text}");
        assert_eq!(off_blocker(agent, "native-test", &live, Some(&Value::Object(copy.clone()))), None);
        assert_eq!(to_file(agent, &restore(agent, "native-test", copy).unwrap()).unwrap(), raw);
        assert!(off_blocker(agent, "native-test", &live, None).is_some());
    }
}
