use serde_json::Value;
use std::path::Path;
use whystack_base::shell_text::shell_commands;

const WORDS: [&str; 10] =
    ["token", "secret", "password", "passwd", "auth", "credential", "cookie", "api_key", "apikey", "private_key"];

const SERVERS: [&str; 2] = ["mcpServers", "mcp_servers"];

const FREE: [&str; 5] = ["enabledPlugins", "plugins", "projects", "mcpServers", "mcp_servers"];

const COMMANDS: [&str; 4] = ["command", "args", "headers", "notify"];

const PLAIN_PATHS: [&str; 7] = ["", "/mcp", "/sse", "/mcp/sse", "/v1/mcp", "/v1/sse", "/mcp/v1"];

pub fn secret_word(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    WORDS.iter().any(|w| lower.contains(w)) || lower.ends_with("key")
}

fn named(name: &str) -> bool {
    secret_word(name) || SERVERS.contains(&name)
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
}

fn urls(text: &str) -> impl Iterator<Item = &str> {
    text.split("://")
        .skip(1)
        .map(|rest| rest.split(|c: char| c.is_whitespace() || "\"'<>,)]}`".contains(c)).next().unwrap_or(""))
}

fn has_user(url: &str) -> bool {
    url.split(['/', '?', '#']).next().is_some_and(|host| host.contains('@'))
}

fn secret_url(url: &str) -> bool {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let path = rest.find('/').map_or("", |i| &rest[i..]);
    url.contains(['?', '#']) || has_user(rest) || !PLAIN_PATHS.contains(&path.trim_end_matches('/'))
}

const CURL_VALUES: &str = "AbcCdDeEFHKmoPQrTtUuwxXYyz";

fn curl_before(args: &[String], i: usize) -> bool {
    args[..i].iter().any(|a| a.rsplit('/').next() == Some("curl"))
}

fn short_value<'a>(word: &'a str, next: &'a str) -> Option<(char, &'a str)> {
    let body = word.strip_prefix('-').filter(|b| !b.starts_with('-'))?;
    let at = body.find(|c| CURL_VALUES.contains(c))?;
    let flag = body[at..].chars().next()?;
    let rest = &body[at + flag.len_utf8()..];
    Some((flag, if rest.is_empty() { next } else { rest }))
}

fn user_flag(args: &[String]) -> bool {
    args.iter().enumerate().any(|(i, w)| {
        let next = args.get(i + 1).map_or("", String::as_str);
        let curl = curl_before(args, i);
        if curl && let Some((flag, value)) = short_value(w, next) {
            return match flag {
                'u' | 'U' | 'H' => value.contains(':'),
                'b' => value.contains('='),
                _ => false,
            };
        }
        let flags =
            [("--user", ':'), ("--proxy-user", ':'), ("--header", ':'), ("--cookie", '='), ("-u", ':'), ("-H", ':')];
        let Some((flag, mark)) =
            flags.into_iter().filter(|(f, _)| curl || *f != "--cookie").find(|(f, _)| w.starts_with(f))
        else {
            return false;
        };
        let rest = w[flag.len()..].strip_prefix('=').unwrap_or(&w[flag.len()..]);
        let value = if rest.is_empty() { next } else { rest };
        value.contains(mark)
    })
}

fn secret_args(args: &[String]) -> bool {
    user_flag(args)
        || args.iter().any(|a| {
            let inner = shell_commands(a);
            words(a).any(secret_word)
                || urls(a).any(secret_url)
                || (inner != [[a.clone()]] && inner.iter().any(|c| secret_args(c)))
        })
}

fn comments(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut quote, mut escaped, mut start) = (None::<&str>, false, None);
    let mut i = 0;
    while i < text.len() {
        let rest = &text[i..];
        let c = rest.chars().next().unwrap_or(' ');
        if let Some(from) = start {
            if c == '\n' {
                out.push(&text[from..i]);
                start = None;
            }
        } else if let Some(q) = quote {
            if escaped {
                escaped = false;
            } else if c == '\\' && q.starts_with('"') {
                escaped = true;
            } else if rest.starts_with(q) {
                quote = None;
                let run = rest.len() - rest.trim_start_matches(c).len();
                i += if q.len() == 3 { run.min(5) } else { 1 };
                continue;
            } else if c == '\n' && q.len() == 1 {
                quote = None;
            }
        } else if let Some(q) = ["\"\"\"", "'''", "\"", "'"].into_iter().find(|q| rest.starts_with(q)) {
            quote = Some(q);
            i += q.len();
            continue;
        } else if c == '#' {
            start = Some(i);
        }
        i += c.len_utf8();
    }
    out.extend(start.map(|from| &text[from..]));
    out
}

fn secret_string(text: &str, parent: &str) -> bool {
    let text = text.replace("\\/", "/");
    text.to_ascii_lowercase().contains("bearer ")
        || urls(&text).any(has_user)
        || (parent == "url" && secret_url(&text))
        || (COMMANDS.contains(&parent) && shell_commands(&text).iter().any(|c| secret_args(c)))
        || (parent.to_ascii_lowercase().contains("header")
            && text.split(['\n', ',']).any(|h| h.split_once(':').is_some_and(|(name, _)| secret_word(name.trim()))))
}

fn secret_in(value: &Value, parent: &str) -> Option<Vec<String>> {
    match value {
        Value::Object(map) => map.iter().find_map(|(k, v)| {
            if !FREE.contains(&parent) && named(k) {
                Some(vec![k.clone()])
            } else {
                secret_in(v, k).map(|inner| [vec![k.clone()], inner].concat())
            }
        }),
        Value::Array(list)
            if COMMANDS.contains(&parent)
                && secret_args(&list.iter().filter_map(Value::as_str).map(str::to_string).collect::<Vec<_>>()) =>
        {
            Some(Vec::new())
        }
        Value::Array(list) => list
            .iter()
            .enumerate()
            .find_map(|(i, v)| secret_in(v, parent).map(|inner| [vec![i.to_string()], inner].concat())),
        Value::String(text) => secret_string(text, parent).then(Vec::new),
        _ => None,
    }
}

pub fn secret_at(path: &Value, value: &Value) -> Option<String> {
    let path: Vec<String> = path.as_array()?.iter().filter_map(Value::as_str).map(str::to_string).collect();
    let parent = path.last().map_or("", String::as_str);
    let named_path =
        path.iter().enumerate().any(|(i, p)| (i == 0 || !FREE.contains(&path[i - 1].as_str())) && named(p));
    let inner = secret_in(value, parent).or_else(|| named_path.then(Vec::new));
    inner.map(|inner| [path.clone(), inner].concat().join("."))
}

fn raw_secret(text: &str) -> bool {
    let text = text.replace("\\/", "/");
    text.to_ascii_lowercase().contains("bearer ") || urls(&text).any(has_user) || words(&text).any(named)
}

pub fn secret_text(file: &Path, text: &str) -> bool {
    match whystack_base::config_text::parse(file, text) {
        Some(value) => {
            secret_in(&value, "").is_some()
                || (whystack_base::config_text::is_toml(file) && comments(text).into_iter().any(raw_secret))
        }
        None => raw_secret(text),
    }
}

pub struct CopySecrets {
    pub old: bool,
    pub new: bool,
}

pub fn secret_copy(file: &Path, data: &Value) -> CopySecrets {
    let keys: Vec<&Value> = data["keys"].as_array().into_iter().flatten().collect();
    let at = |had: &str, value: &str| {
        keys.iter().any(|k| k[had] == Value::Bool(true) && secret_at(&k["path"], &k[value]).is_some())
    };
    CopySecrets {
        old: at("had", "old") || data["old"].as_str().is_some_and(|t| secret_text(file, t)),
        new: at("new_had", "new"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn old(path: Value, value: Value) -> Option<String> {
        secret_at(&path, &value)
    }

    #[test]
    fn finds_secrets_by_key_name() {
        assert_eq!(old(json!(["env", "API_TOKEN"]), json!("t")).as_deref(), Some("env.API_TOKEN"));
        assert_eq!(
            old(json!(["mcp_servers", "x"]), json!({ "env": { "accessKey": "a" } })).as_deref(),
            Some("mcp_servers.x.env.accessKey")
        );
        assert_eq!(old(json!(["enabledPlugins", "figma@whystack"]), json!(false)), None);
    }

    #[test]
    fn free_names_are_no_secret() {
        assert_eq!(old(json!(["enabledPlugins", "auth0@x"]), json!(false)), None);
        assert_eq!(old(json!(["projects"]), json!({ "/Users/x/auth-service": { "trust_level": "trusted" } })), None);
        assert!(old(json!(["projects", "/p", "mcpServers"]), json!({})).is_some());
        assert_eq!(
            old(json!(["mcp_servers", "secret", "command"]), json!("x")).as_deref(),
            Some("mcp_servers.secret.command")
        );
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

    fn copy(file: &str, data: Value) -> bool {
        secret_copy(Path::new(file), &data).old
    }

    #[test]
    fn finds_secrets_in_undo_copies() {
        assert!(copy("config.toml", json!({ "old": "[mcp_servers.x.env]\nGITHUB_TOKEN = \"g\"\n" })));
        assert!(copy("config.toml", json!({ "old": "model = \"o\"\n# API_TOKEN = \"t\"\n" })));
        assert!(copy("notes", json!({ "old": "SIGNING_KEY=abc" })));
        assert!(copy("a.json", json!({ "old": "{\"u\": \"https:\\/\\/u:p@db.example\"}" })));
        assert!(copy(
            "a.json",
            json!({ "old": "{\"hooks\": {\"Stop\": [{\"hooks\": [{\"type\": \"http\", \"url\": \"https://hooks.example/services/T0/B0/XYZ\"}]}]}}" })
        ));
        assert!(!copy("a.json", json!({ "old": "{\"enabledPlugins\": {\"auth0@x\": true}}" })));
        assert!(!copy(
            "config.toml",
            json!({ "old": "url = \"https://example.com\"\n[plugins.\"figma@whystack\"]\n" })
        ));
        assert!(!copy("config.toml", json!({ "old": "model = \"o\"\n" })));
        assert!(!copy(
            "config.toml",
            json!({ "old": "[projects.\"/work/#auth-service\"]\ntrust_level = \"trusted\"\n" })
        ));
        assert!(copy("config.toml", json!({ "old": "x = \"\"\"\na\n\"\"\" # API_TOKEN = \"t\"\n" })));
        assert!(!copy("config.toml", json!({ "old": "x = \"\"\"\n# token\n\"\"\"\n" })));
        assert!(copy("config.toml", json!({ "old": "x = \"\"\"say \"hi\"\"\"\"\" # API_TOKEN = \"t\"\n" })));
        assert!(!copy("exclude", json!({ "old": ".claude/settings.local.json\n" })));
        let header = json!({ "path": ["x", "http_headers"], "had": true, "old": { "Authorization": "Bearer t" }, "new_had": false, "new": null });
        assert!(copy("config.toml", json!({ "keys": [header] })));
        let added = json!({ "path": ["mcp_servers", "x"], "had": false, "old": null, "new_had": true, "new": { "command": "x" } });
        let found = secret_copy(Path::new("config.toml"), &json!({ "keys": [added] }));
        assert!(!found.old && found.new);
        assert!(!copy(
            "config.toml",
            json!({ "keys": [{ "path": ["plugins", "a"], "had": true, "old": true, "new_had": true, "new": false }], "made": true })
        ));
        assert!(!copy("config.toml", json!({})));
    }

    #[test]
    fn finds_credentials_in_commands() {
        assert!(old(json!(["hooks"]), json!({ "command": "curl --user me:pw https://x" })).is_some());
        assert!(old(json!(["hooks"]), json!({ "command": "curl -u me:pw https://x" })).is_some());
        assert!(old(json!(["hooks"]), json!({ "command": "curl -ume:pw https://x" })).is_some());
        assert!(
            old(json!(["hooks"]), json!({ "command": "curl -d x https://hooks.example/services/T0/B0/XYZ" })).is_some()
        );
        assert_eq!(old(json!(["hooks"]), json!({ "command": "bin/whystack check" })), None);
        assert_eq!(
            old(json!(["hooks"]), json!({ "command": "python3 -u hook.py && sort -u x && git push -u origin" })),
            None
        );
        assert_eq!(old(json!(["hooks"]), json!({ "command": "curl -s https://mcp.example.com/mcp" })), None);
        assert!(old(json!(["hooks"]), json!({ "command": "curl -u 'Jane Doe:pw' https://example.com" })).is_some());
        assert!(old(json!(["notify"]), json!(["curl", "-u", "service:pw", "https://example.com"])).is_some());
        assert!(old(json!(["hooks"]), json!({ "command": "sh -c 'curl -u svc:pw https://example.com'" })).is_some());
        assert!(old(json!(["hooks"]), json!({ "command": "curl -b 'sid=abc' https://example.com" })).is_some());
        assert!(old(json!(["hooks"]), json!({ "command": "curl -bsid=abc https://example.com" })).is_some());
        assert_eq!(old(json!(["hooks"]), json!({ "command": "ls -b x" })), None);
        assert!(old(json!(["hooks"]), json!({ "command": "curl -sSb 'sid=abc' https://example.com" })).is_some());
        assert!(
            old(json!(["hooks"]), json!({ "command": "/usr/bin/curl --cookie sid=abc https://example.com" })).is_some()
        );
        assert_eq!(old(json!(["hooks"]), json!({ "command": "git checkout -b release=next" })), None);
        assert_eq!(old(json!(["hooks"]), json!({ "command": "curl -sSo out=1 https://example.com" })), None);
        assert!(old(json!(["hooks"]), json!({ "command": "reply=$(curl -b sid=abc https://example.com)" })).is_some());
        assert!(old(json!(["hooks"]), json!({ "command": "curl -sNb sid=abc https://example.com" })).is_some());
        assert!(old(json!(["hooks"]), json!({ "command": "curl -U proxy:pw https://example.com" })).is_some());
        assert_eq!(
            old(json!(["hooks"]), json!({ "command": "command -v curl && git checkout -b release=next" })),
            None
        );
        assert!(
            old(json!(["hooks"]), json!({ "command": "curl -d 'event=done;' -b sid=abc https://example.com" }))
                .is_some()
        );
        assert!(
            old(json!(["hooks"]), json!({ "command": "curl -d $(date +%s) -b sid=abc https://example.com" })).is_some()
        );
        assert!(old(json!(["hooks"]), json!({ "command": "curl -b \\\n  sid=abc https://example.com" })).is_some());
        assert!(old(json!(["env"]), json!({ "ANTHROPIC_CUSTOM_HEADERS": "X-Team: a\nX-API-Key: k" })).is_some());
        assert_eq!(old(json!(["env"]), json!({ "ANTHROPIC_CUSTOM_HEADERS": "X-Team: a" })), None);
        assert_eq!(old(json!(["notify"]), json!(["say", "done"])), None);
    }
}
