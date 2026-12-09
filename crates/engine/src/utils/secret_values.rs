use serde_json::Value;
use std::path::Path;

const WORDS: [&str; 10] = ["token", "secret", "password", "passwd", "auth", "credential", "cookie", "api_key", "apikey", "private_key"];

pub fn secret_word(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    WORDS.iter().any(|w| name.contains(w)) || name.ends_with("key")
}

pub fn secret_in(value: &Value) -> Option<String> {
    match value {
        Value::Object(map) => map.iter().find_map(|(k, v)| {
            if secret_word(k) {
                Some(k.clone())
            } else {
                secret_in(v).map(|inner| format!("{k}.{inner}"))
            }
        }),
        _ => None,
    }
}

pub fn secret_at(path: &Value, value: &Value) -> Option<String> {
    let path: Vec<&str> = path.as_array()?.iter().filter_map(Value::as_str).collect();
    let inner = secret_in(value);
    (path.iter().any(|p| secret_word(p)) || inner.is_some())
        .then(|| path.iter().map(|p| p.to_string()).chain(inner).collect::<Vec<_>>().join("."))
}

pub fn secret_text(file: &Path, text: &str) -> bool {
    match whystack_base::config_text::parse(file, text) {
        Some(value) => secret_in(&value).is_some(),
        None => {
            let text = text.to_ascii_lowercase();
            WORDS.iter().any(|w| text.contains(w))
        }
    }
}

pub fn secret_copy(file: &Path, data: &Value) -> bool {
    let keys = data["keys"].as_array().into_iter().flatten();
    let in_keys = keys.clone().any(|k| secret_at(&k["path"], &k["old"]).is_some() || secret_at(&k["path"], &k["new"]).is_some());
    in_keys || data["old"].as_str().is_some_and(|text| secret_text(file, text))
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
    fn finds_secrets_in_undo_copies() {
        let toml = Path::new("config.toml");
        assert!(secret_copy(toml, &json!({ "old": "[mcp_servers.x.env]\nGITHUB_TOKEN = \"g\"\n" })));
        assert!(!secret_copy(toml, &json!({ "old": "model = \"o\"\n" })));
        assert!(secret_copy(Path::new("notes"), &json!({ "old": "password=1" })));
        assert!(!secret_copy(Path::new("exclude"), &json!({ "old": ".claude/settings.local.json\n" })));
        assert!(secret_copy(toml, &json!({ "keys": [{ "path": ["x", "http_headers"], "old": { "Authorization": "Bearer t" }, "new": null }] })));
        assert!(!secret_copy(toml, &json!({ "keys": [{ "path": ["plugins", "a"], "old": true, "new": false }], "made": true })));
        assert!(!secret_copy(toml, &json!({})));
    }
}
