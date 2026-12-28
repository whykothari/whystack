use crate::utils::secret_values::secret_word;
use serde_json::{Value, json};
use whystack_providers::mcp_servers::sync::only_reference;

const PREFIXES: [&str; 14] = [
    "ghp_",
    "gho_",
    "ghs_",
    "github_pat_",
    "glpat-",
    "sk-",
    "sk_live_",
    "rk_live_",
    "AKIA",
    "xoxb-",
    "xoxp-",
    "AIza",
    "shpat_",
    "figd_",
];

fn value_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

fn literal(text: &str) -> bool {
    let run: String = text.trim_start_matches(['"', '\'', ' ', '\\']).chars().take_while(|c| value_char(*c)).collect();
    run.len() >= 12 && run.bytes().any(|b| b.is_ascii_digit()) && run.bytes().any(|b| b.is_ascii_alphabetic())
}

fn known_token(text: &str) -> bool {
    text.split(|c: char| !value_char(c))
        .any(|word| PREFIXES.iter().any(|p| word.strip_prefix(p).is_some_and(|rest| rest.len() >= 16 && literal(rest))))
}

fn after_bearer(text: &str) -> bool {
    text.to_ascii_lowercase()
        .match_indices("bearer ")
        .any(|(at, word)| text.get(at + word.len()..).is_some_and(literal))
}

fn assigned(line: &str) -> bool {
    line.match_indices(['=', ':', ' ']).any(|(at, _)| {
        let name = line[..at].trim_end_matches(['"', '\'', ' ', '\\']);
        let start = name.rfind(|c: char| !value_char(c)).map_or(0, |i| i + 1);
        let flag = name[start..].starts_with("--");
        secret_word(&name[start..]) && (flag || !line[at..].starts_with(' ')) && literal(&line[at + 1..])
    })
}

fn user_in_url(text: &str) -> bool {
    text.split("://").skip(1).any(|rest| {
        let host = rest.split(|c: char| c.is_whitespace() || "/\"'`<>)?".contains(c)).next().unwrap_or("");
        host.split_once('@').is_some_and(|(user, _)| user.contains(':') && !user.contains(['$', '{']))
    })
}

pub fn holds_secret(text: &str) -> bool {
    known_token(text)
        || (text.contains("-----BEGIN") && text.contains("PRIVATE KEY-----"))
        || after_bearer(text)
        || user_in_url(text)
        || text.lines().any(assigned)
}

pub fn random(text: &str) -> bool {
    let long = |word: &str, digits: usize| {
        word.len() >= 20
            && word.bytes().filter(u8::is_ascii_digit).count() >= digits
            && word.bytes().any(|b| b.is_ascii_alphabetic())
    };
    text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).any(|w| long(w, 1))
        || text.split(|c: char| !value_char(c)).any(|w| long(w, 4))
}

pub fn secret_value(name: &str, value: &str) -> bool {
    !value.is_empty() && !only_reference(value) && (secret_word(name) || holds_secret(value) || random(value))
}

pub fn secret_server(server: &Value) -> bool {
    let maps = ["env", "headers"].iter().filter_map(|k| server[k].as_object()).flatten();
    let url = server["url"].as_str().unwrap_or("");
    let args: Vec<&str> = server["args"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let flag = |pair: &[&str]| pair[0].starts_with('-') && secret_word(pair[0]) && !only_reference(pair[1]);
    maps.into_iter().any(|(k, v)| secret_value(k, v.as_str().unwrap_or_default()))
        || url.contains('?')
        || user_in_url(url)
        || random(url)
        || holds_secret(&args.join(" "))
        || args.iter().any(|a| random(a))
        || args.windows(2).any(flag)
}

pub fn hide(name: &str, value: &Value) -> Value {
    match value {
        Value::Object(map) => map
            .iter()
            .map(|(k, v)| {
                let private = ["env", "environment", "headers", "http_headers"].contains(&name) && v.is_string();
                (k.clone(), if private { json!("hidden") } else { hide(k, v) })
            })
            .collect::<serde_json::Map<_, _>>()
            .into(),
        Value::Array(list) if name == "args" && secret_server(&json!({ "args": list })) => json!(["hidden"]),
        Value::Array(list) => list.iter().map(|v| hide(name, v)).collect(),
        Value::String(text) if secret_value(name, text) && (secret_word(name) || holds_secret(text)) => json!("hidden"),
        Value::String(text) if name == "url" && secret_server(&json!({ "url": text })) => json!("hidden"),
        _ => value.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_real_secrets_and_leaves_plain_text() {
        let token = ["ghp", "_a1b2c3d4e5f6g7h8i9j0"].concat();
        for text in [
            token.clone(),
            format!("curl -H 'Authorization: Bearer {token}'"),
            "API_KEY=\"abcd1234efgh5678\"".into(),
            "run --token abcd1234efgh5678".into(),
            "https://me:pass@example.com/x".into(),
        ] {
            assert!(holds_secret(&text), "{text}");
        }
        for text in ["API_KEY=your_api_key_here", "Bearer ${TOKEN}", "python3 check-tokens.py", "a key: value"] {
            assert!(!holds_secret(text), "{text}");
        }
        assert!(secret_server(&json!({ "env": { "TOKEN": "short" } })));
        assert!(!secret_server(
            &json!({ "env": { "LEVEL": "info", "KEY": "${KEY}" }, "args": ["-y", "@org/server@2025.12.18"] })
        ));
        assert!(!hide("", &json!({ "mcpServers": { "a": { "env": { "A": "x" } } } })).to_string().contains("\"x\""));
    }
}
