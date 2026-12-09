use serde_json::Value;

const WORDS: [&str; 10] = ["token", "secret", "password", "passwd", "auth", "credential", "cookie", "api_key", "apikey", "private_key"];

const SERVERS: [&str; 2] = ["mcpServers", "mcp_servers"];

pub fn secret_word(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    SERVERS.contains(&name) || WORDS.iter().any(|w| lower.contains(w)) || lower.ends_with("key")
}

fn secret_value(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("bearer ")
        || lower.split("://").skip(1).any(|rest| rest.split(['/', '?', '#']).next().is_some_and(|host| host.contains('@')))
}

fn secret_in(value: &Value) -> Option<Vec<String>> {
    match value {
        Value::Object(map) => map.iter().find_map(|(k, v)| {
            if secret_word(k) {
                Some(vec![k.clone()])
            } else {
                secret_in(v).map(|inner| [vec![k.clone()], inner].concat())
            }
        }),
        Value::Array(list) => list.iter().enumerate().find_map(|(i, v)| secret_in(v).map(|inner| [vec![i.to_string()], inner].concat())),
        Value::String(text) => secret_value(text).then(Vec::new),
        _ => None,
    }
}

pub fn secret_at(path: &Value, value: &Value) -> Option<String> {
    let path: Vec<String> = path.as_array()?.iter().filter_map(Value::as_str).map(str::to_string).collect();
    let inner = secret_in(value).or_else(|| path.iter().any(|p| secret_word(p)).then(Vec::new));
    inner.map(|inner| [path, inner].concat().join("."))
}

pub fn secret_text(text: &str) -> bool {
    secret_value(text) || text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).any(secret_word)
}

pub fn secret_copy(data: &Value) -> bool {
    let keys = data["keys"].as_array().into_iter().flatten();
    let in_keys = keys.clone().any(|k| secret_at(&k["path"], &k["old"]).is_some() || secret_at(&k["path"], &k["new"]).is_some());
    in_keys || data["old"].as_str().is_some_and(secret_text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn finds_secrets_by_key_name() {
        assert_eq!(secret_at(&json!(["env", "API_TOKEN"]), &json!("t")).as_deref(), Some("env.API_TOKEN"));
        assert_eq!(secret_at(&json!(["mcp_servers", "x"]), &json!({ "env": { "accessKey": "a" } })).as_deref(), Some("mcp_servers.x.env.accessKey"));
        assert_eq!(secret_at(&json!(["enabledPlugins", "figma@whystack"]), &json!(false)), None);
    }

    #[test]
    fn finds_secrets_in_arrays_values_and_servers() {
        let hook = json!([{ "hooks": [{ "type": "http", "headers": { "Authorization": "Bearer t" } }] }]);
        assert_eq!(secret_at(&json!(["hooks", "Stop"]), &hook).as_deref(), Some("hooks.Stop.0.hooks.0.headers.Authorization"));
        assert!(secret_at(&json!(["mcp_servers", "db"]), &json!({ "command": "x" })).is_some());
        assert!(secret_at(&json!(["x"]), &json!({ "url": "https://u:p@db.example.com/x" })).is_some());
        assert!(secret_at(&json!(["x"]), &json!({ "args": ["--header", "Bearer t"] })).is_some());
        assert_eq!(secret_at(&json!(["x"]), &json!({ "url": "https://example.com/a@b" })), None);
        assert_eq!(secret_at(&json!(["disabledMcpServers"]), &json!(["a"])), None);
    }

    #[test]
    fn finds_secrets_in_undo_copies() {
        assert!(secret_copy(&json!({ "old": "[mcp_servers.x.env]\nGITHUB_TOKEN = \"g\"\n" })));
        assert!(secret_copy(&json!({ "old": "model = \"o\"\n# API_TOKEN = \"t\"\n" })));
        assert!(secret_copy(&json!({ "old": "SIGNING_KEY=abc" })));
        assert!(!secret_copy(&json!({ "old": "model = \"o\"\n" })));
        assert!(!secret_copy(&json!({ "old": ".claude/settings.local.json\n" })));
        assert!(secret_copy(&json!({ "keys": [{ "path": ["x", "http_headers"], "old": { "Authorization": "Bearer t" }, "new": null }] })));
        assert!(!secret_copy(&json!({ "keys": [{ "path": ["plugins", "a"], "old": true, "new": false }], "made": true })));
        assert!(!secret_copy(&json!({})));
    }
}
