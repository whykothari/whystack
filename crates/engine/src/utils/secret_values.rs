use serde_json::Value;

const WORDS: [&str; 10] = ["token", "secret", "password", "passwd", "auth", "credential", "cookie", "api_key", "apikey", "private_key"];

const SERVERS: [&str; 2] = ["mcpServers", "mcp_servers"];

const FREE: [&str; 6] = ["enabledPlugins", "plugins", "domains", "projects", "mcpServers", "mcp_servers"];

const COMMANDS: [&str; 3] = ["command", "args", "headers"];

const PLAIN_PATHS: [&str; 7] = ["", "/mcp", "/sse", "/mcp/sse", "/v1/mcp", "/v1/sse", "/mcp/v1"];

#[derive(Clone, Copy, PartialEq)]
pub enum Scope {
    Old,
    Wrote,
}

pub fn secret_word(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    WORDS.iter().any(|w| lower.contains(w)) || lower.ends_with("key")
}

fn named(name: &str, scope: Scope) -> bool {
    secret_word(name) || (scope == Scope::Old && SERVERS.contains(&name))
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
}

fn urls(text: &str) -> impl Iterator<Item = &str> {
    text.split("://").skip(1).map(|rest| rest.split(|c: char| c.is_whitespace() || "\"'<>,)]}`".contains(c)).next().unwrap_or(""))
}

fn has_user(url: &str) -> bool {
    url.split(['/', '?', '#']).next().is_some_and(|host| host.contains('@'))
}

fn secret_url(url: &str) -> bool {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let path = rest.find('/').map_or("", |i| &rest[i..]);
    url.contains(['?', '#']) || has_user(rest) || !PLAIN_PATHS.contains(&path.trim_end_matches('/'))
}

fn secret_string(text: &str, parent: &str) -> bool {
    let text = text.replace("\\/", "/");
    text.to_ascii_lowercase().contains("bearer ")
        || urls(&text).any(has_user)
        || (parent == "url" && secret_url(&text))
        || (COMMANDS.contains(&parent) && words(&text).any(secret_word))
}

fn secret_in(value: &Value, parent: &str, scope: Scope) -> Option<Vec<String>> {
    match value {
        Value::Object(map) => map.iter().find_map(|(k, v)| {
            if !FREE.contains(&parent) && named(k, scope) {
                Some(vec![k.clone()])
            } else {
                secret_in(v, k, scope).map(|inner| [vec![k.clone()], inner].concat())
            }
        }),
        Value::Array(list) => list
            .iter()
            .enumerate()
            .find_map(|(i, v)| secret_in(v, parent, scope).map(|inner| [vec![i.to_string()], inner].concat())),
        Value::String(text) => secret_string(text, parent).then(Vec::new),
        _ => None,
    }
}

pub fn secret_at(path: &Value, value: &Value, scope: Scope) -> Option<String> {
    let path: Vec<String> = path.as_array()?.iter().filter_map(Value::as_str).map(str::to_string).collect();
    let parent = path.last().map_or("", String::as_str);
    let named_path = path.iter().enumerate().any(|(i, p)| (i == 0 || !FREE.contains(&path[i - 1].as_str())) && named(p, scope));
    let inner = secret_in(value, parent, scope).or_else(|| named_path.then(Vec::new));
    inner.map(|inner| [path.clone(), inner].concat().join("."))
}

pub fn secret_text(text: &str) -> bool {
    let text = text.replace("\\/", "/");
    text.to_ascii_lowercase().contains("bearer ") || urls(&text).any(has_user) || words(&text).any(|w| named(w, Scope::Old))
}

pub fn secret_copy(data: &Value) -> bool {
    let keys = data["keys"].as_array().into_iter().flatten();
    let in_keys = keys.clone().any(|k| secret_at(&k["path"], &k["old"], Scope::Old).is_some());
    in_keys || data["old"].as_str().is_some_and(secret_text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn old(path: Value, value: Value) -> Option<String> {
        secret_at(&path, &value, Scope::Old)
    }

    #[test]
    fn finds_secrets_by_key_name() {
        assert_eq!(old(json!(["env", "API_TOKEN"]), json!("t")).as_deref(), Some("env.API_TOKEN"));
        assert_eq!(old(json!(["mcp_servers", "x"]), json!({ "env": { "accessKey": "a" } })).as_deref(), Some("mcp_servers.x.env.accessKey"));
        assert_eq!(old(json!(["enabledPlugins", "figma@whystack"]), json!(false)), None);
    }

    #[test]
    fn free_names_are_no_secret() {
        assert_eq!(old(json!(["enabledPlugins", "auth0@x"]), json!(false)), None);
        assert_eq!(old(json!(["features", "network_proxy", "domains", "oauth2.googleapis.com"]), json!("allow")), None);
        assert_eq!(old(json!(["projects"]), json!({ "/Users/x/auth-service": { "trust_level": "trusted" } })), None);
        assert!(old(json!(["projects", "/p", "mcpServers"]), json!({})).is_some());
        assert_eq!(secret_at(&json!(["mcp_servers", "secret"]), &json!({ "command": "x" }), Scope::Wrote), None);
    }

    #[test]
    fn finds_secrets_in_arrays_values_and_servers() {
        let hook = json!([{ "hooks": [{ "type": "http", "headers": { "Authorization": "Bearer t" } }] }]);
        assert_eq!(old(json!(["hooks", "Stop"]), hook).as_deref(), Some("hooks.Stop.0.hooks.0.headers.Authorization"));
        let curl = json!([{ "hooks": [{ "type": "command", "command": "curl -H 'X-API-Key: k' x" }] }]);
        assert!(old(json!(["hooks", "Stop"]), curl).is_some());
        assert!(old(json!(["mcp_servers", "db"]), json!({ "command": "x" })).is_some());
        assert!(old(json!(["x"]), json!({ "u": "https:\\/\\/u:p@db.example.com/x" })).is_some());
        assert!(old(json!(["x"]), json!({ "url": "https://hooks.example.com/services/T0/B0/XYZ" })).is_some());
        assert!(old(json!(["x"]), json!({ "url": "https://example.com/hook?api_key=k" })).is_some());
        assert_eq!(old(json!(["x"]), json!({ "url": "https://mcp.example.com/mcp" })), None);
        assert_eq!(old(json!(["x"]), json!({ "note": "see https://example.com" })), None);
        assert_eq!(old(json!(["disabledMcpServers"]), json!(["a"])), None);
    }

    #[test]
    fn a_stack_server_is_no_secret_as_written() {
        let def = json!({ "command": "npx", "args": ["-y", "@modelcontextprotocol/server-github"] });
        assert!(old(json!(["mcp_servers", "github"]), def.clone()).is_some());
        assert_eq!(secret_at(&json!(["mcp_servers", "github"]), &def, Scope::Wrote), None);
        assert!(secret_at(&json!(["mcp_servers", "x"]), &json!({ "env": { "GITHUB_TOKEN": "g" } }), Scope::Wrote).is_some());
    }

    #[test]
    fn finds_secrets_in_undo_copies() {
        assert!(secret_copy(&json!({ "old": "[mcp_servers.x.env]\nGITHUB_TOKEN = \"g\"\n" })));
        assert!(secret_copy(&json!({ "old": "model = \"o\"\n# API_TOKEN = \"t\"\n" })));
        assert!(secret_copy(&json!({ "old": "SIGNING_KEY=abc" })));
        assert!(secret_copy(&json!({ "old": "{\"u\": \"https:\\/\\/u:p@db.example\"}" })));
        assert!(!secret_copy(&json!({ "old": "url = \"https://example.com\"\n[plugins.\"figma@whystack\"]\n" })));
        assert!(!secret_copy(&json!({ "old": "model = \"o\"\n" })));
        assert!(!secret_copy(&json!({ "old": ".claude/settings.local.json\n" })));
        assert!(secret_copy(&json!({ "keys": [{ "path": ["x", "http_headers"], "old": { "Authorization": "Bearer t" }, "new": null }] })));
        assert!(!secret_copy(&json!({ "keys": [{ "path": ["plugins", "a"], "old": true, "new": false }], "made": true })));
        assert!(!secret_copy(&json!({})));
    }
}
