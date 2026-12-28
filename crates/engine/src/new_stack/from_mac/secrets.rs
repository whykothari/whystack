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

const NAMES: [&str; 11] = [
    "password",
    "passwd",
    "passphrase",
    "secret",
    "api_key",
    "apikey",
    "private_key",
    "privatekey",
    "access_key",
    "accesskey",
    "signing_key",
];

const PLACEHOLDERS: [&str; 9] =
    ["your", "xxx", "changeme", "change_me", "change-me", "example", "placeholder", "redacted", "..."];

const PLAIN_WORDS: [&str; 16] = [
    "string",
    "required",
    "optional",
    "number",
    "boolean",
    "integer",
    "object",
    "inherit",
    "hidden",
    "missing",
    "invalid",
    "default",
    "undefined",
    "unknown",
    "secret",
    "password",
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

fn secret_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase().replace('-', "_");
    let upper = name.bytes().all(|b| !b.is_ascii_lowercase());
    NAMES.iter().any(|n| lower.contains(n))
        || ["token", "credential", "credentials"].iter().any(|n| lower.ends_with(n))
        || (upper && ["_KEY", "_PASS", "_PWD", "_PAT"].iter().any(|n| name.ends_with(n)))
}

fn stand_in(name: &str, value: &str) -> bool {
    let (name, value) = (name.to_ascii_lowercase(), value.to_ascii_lowercase());
    let ends = |long: &str, short: &str| {
        long.strip_suffix(short).is_some_and(|rest| rest.is_empty() || rest.ends_with(['_', '-', '.']))
    };
    value.contains(['$', '{', '<', '(', '[', '*'])
        || value.starts_with(['/', '~', '.', '%'])
        || PLACEHOLDERS.iter().any(|p| value.contains(p))
        || PLAIN_WORDS.contains(&value.as_str())
        || ends(&value, &name)
        || ends(&name, &value)
}

fn short_secret(name: &str, sep: char, after: &str) -> bool {
    if !secret_name(name.trim_start_matches('-')) || after.starts_with('=') {
        return false;
    }
    let text = after.trim_start_matches([' ', '\\']);
    let quote = text.chars().next().filter(|c| ['"', '\''].contains(c));
    let (value, rest) = match quote {
        Some(quote) => text[1..].split_once(quote).unwrap_or((&text[1..], "")),
        None => {
            let end = text.find(|c: char| c.is_whitespace() || "\"'`,;)&|".contains(c)).unwrap_or(text.len());
            text.split_at(end)
        }
    };
    let value = value.trim_end_matches('\\');
    let mixed = value.bytes().any(|b| b.is_ascii_digit()) && value.bytes().any(|b| b.is_ascii_alphabetic());
    let fits = match (quote, sep) {
        (Some(_), _) => !value.contains(char::is_whitespace),
        (None, ':') => mixed && rest.trim_matches([',', ';', ' ', '"', '\'']).is_empty(),
        (None, '=') if !after.starts_with(' ') => mixed || !rest.starts_with([',', ')']),
        _ => mixed,
    };
    fits && value.chars().count() >= 6 && !stand_in(name.trim_start_matches('-'), value)
}

fn assigned(line: &str) -> bool {
    line.match_indices(['=', ':', ' ']).any(|(at, sep)| {
        let name = line[..at].trim_end_matches(['"', '\'', ' ', '\\']);
        let start = name.rfind(|c: char| !value_char(c)).map_or(0, |i| i + 1);
        let flag = name[start..].starts_with("--");
        let (name, after) = (&name[start..], &line[at + 1..]);
        let sep = sep.chars().next().unwrap_or(' ');
        (flag || sep != ' ') && ((secret_word(name) && literal(after)) || short_secret(name, sep, after))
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
            "export DB_PASSWORD=hunter2".into(),
            "SMTP_PASS=correcthorse".into(),
            "password: hunter2".into(),
            r#"{ "client_secret": "abcdef" }"#.into(),
            r#"{\"password\": \"hunter2\"}"#.into(),
            "db_password = 's3cr3t!'".into(),
            "tool --password hunter2".into(),
            "run --token abcd1234efgh5678".into(),
            "https://me:pass@example.com/x".into(),
        ] {
            assert!(holds_secret(&text), "{text}");
        }
        for text in [
            "API_KEY=your_api_key_here",
            "Bearer ${TOKEN}",
            "python3 check-tokens.py",
            "a key: value",
            "export DB_PASSWORD=$PASSWORD",
            "DB_PASSWORD=<password>",
            "DB_PASSWORD=changeme",
            "password: the one that you use to sign in",
            "Password: at least 8 characters",
            "secrets: inherit",
            "token: string;",
            "const token = await getToken()",
            "client = Client(api_key=api_key, token=access_token)",
            "api_key=settings.api_key",
            "if password == \"\":",
            "max_tokens=100000",
            "sort_key=created_at",
            "Use --token to pass a token, and --password prompts for it.",
            "password_file=/run/secrets/db",
            "authors: Jane2 and others",
        ] {
            assert!(!holds_secret(text), "{text}");
        }
        assert!(secret_server(&json!({ "env": { "TOKEN": "short" } })));
        assert!(!secret_server(
            &json!({ "env": { "LEVEL": "info", "KEY": "${KEY}" }, "args": ["-y", "@org/server@2025.12.18"] })
        ));
        assert!(!hide("", &json!({ "mcpServers": { "a": { "env": { "A": "x" } } } })).to_string().contains("\"x\""));
    }
}
