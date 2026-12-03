use crate::providers::{save, seconds_now};
use serde_json::{Map, Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

const SEARCH_URL: &str = "https://registry.modelcontextprotocol.io/v0/servers";
const MAX_INDEX: u64 = 4 * 1024 * 1024;
const MAX_ICON: u64 = 256 * 1024;
const MAX_AGE: u64 = 24 * 60 * 60;
const KEEP_SEARCHES: usize = 40;
const LIMIT: usize = 30;
pub const ICON_PATH: &str = "/mcp-icons/";
const ICON_TYPES: [(&str, &str); 6] = [
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
    ("ico", "image/x-icon"),
    ("svg", "image/svg+xml"),
];

fn cache_dir() -> Result<PathBuf, String> {
    let base = if crate::setup::in_home() {
        crate::setup::whystack_home().ok_or("cannot find your home folder")?
    } else {
        crate::mac::state_dir()?
    };
    Ok(base.join("cache").join("mcp-registry"))
}

fn text(value: &Value, limit: usize) -> String {
    value
        .as_str()
        .unwrap_or_default()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(limit)
        .collect()
}

fn https(value: &Value) -> Option<String> {
    value
        .as_str()
        .filter(|u| {
            u.starts_with("https://") && u.len() <= 2048 && !u.contains(char::is_whitespace)
        })
        .map(str::to_string)
}

fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.to_lowercase().chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_end_matches('-')
        .chars()
        .take(48)
        .collect::<String>()
        .trim_end_matches('-')
        .to_string()
}

fn short_name(id: &str, title: &str) -> String {
    let generic = ["mcp", "server", "mcp-server", "remote", "api"];
    let last = slug(id.rsplit('/').next().unwrap_or(id));
    if !last.is_empty() && !generic.contains(&last.as_str()) {
        return last;
    }
    let from_title = slug(title);
    if !from_title.is_empty() {
        return from_title;
    }
    let space = id.split('/').next().unwrap_or(id);
    let label = space.split('.').nth(1).unwrap_or(space);
    let name = slug(label);
    if name.is_empty() {
        "server".to_string()
    } else {
        name
    }
}

fn env_name(text: &str) -> String {
    let name: String = text
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    if name.starts_with(|c: char| c.is_ascii_digit()) {
        format!("_{name}")
    } else {
        name
    }
}

fn fill_refs(value: &str, inputs: &mut Vec<Value>, secret: bool, about: &str) -> String {
    let mut out = String::new();
    let mut rest = value;
    while let Some(open) = rest.find('{') {
        let Some(close) = rest[open..].find('}') else {
            break;
        };
        let var = env_name(&rest[open + 1..open + close]);
        out.push_str(&rest[..open]);
        out.push_str(&format!("${{{var}}}"));
        if !inputs.iter().any(|i| i["name"] == var.as_str()) {
            inputs.push(json!({ "name": var, "secret": secret, "about": about }));
        }
        rest = &rest[open + close + 1..];
    }
    out.push_str(rest);
    out
}

fn remote(remotes: &[Value]) -> Option<(Value, Vec<Value>)> {
    let pick = remotes
        .iter()
        .filter(|r| https(&r["url"]).is_some_and(|u| !u.contains('{')))
        .find(|r| r["type"] == "streamable-http")
        .or_else(|| {
            remotes
                .iter()
                .find(|r| r["type"] == "sse" && https(&r["url"]).is_some_and(|u| !u.contains('{')))
        })?;
    let mut inputs = Vec::new();
    let mut headers = Map::new();
    for header in pick["headers"].as_array().into_iter().flatten() {
        let name = text(&header["name"], 80);
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            continue;
        }
        let secret = header["isSecret"] == true;
        let about = text(&header["description"], 200);
        let value = match header["value"].as_str() {
            Some(v) if v.contains('{') => {
                fill_refs(&text(&header["value"], 200), &mut inputs, secret, &about)
            }
            Some(v) if !secret => v.chars().take(200).collect(),
            _ => {
                let var = env_name(&name);
                inputs.push(json!({ "name": var, "secret": secret, "about": about }));
                format!("${{{var}}}")
            }
        };
        headers.insert(name, json!(value));
    }
    let mut definition = json!({ "type": pick["type"], "url": pick["url"] });
    if !headers.is_empty() {
        definition["headers"] = Value::Object(headers);
    }
    Some((definition, inputs))
}

fn package(packages: &[Value]) -> Option<(Value, Vec<Value>)> {
    let pick = packages.iter().find(|p| {
        matches!(p["registryType"].as_str(), Some("npm" | "pypi"))
            && p["transport"]["type"] == "stdio"
    })?;
    let id = text(&pick["identifier"], 200);
    let version = text(&pick["version"], 64);
    let safe = |t: &str| {
        !t.is_empty()
            && t.chars()
                .all(|c| c.is_ascii_alphanumeric() || "@/._-".contains(c))
    };
    if !safe(&id)
        || !version
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ".-+".contains(c))
    {
        return None;
    }
    let mut args = match pick["registryType"].as_str() {
        Some("npm") => vec![
            json!("-y"),
            json!(if version.is_empty() {
                id.clone()
            } else {
                format!("{id}@{version}")
            }),
        ],
        _ => vec![json!(if version.is_empty() {
            id.clone()
        } else {
            format!("{id}=={version}")
        })],
    };
    for arg in pick["packageArguments"].as_array().into_iter().flatten() {
        let value = arg["value"].as_str().or_else(|| arg["default"].as_str());
        match (arg["type"].as_str(), value) {
            (Some("positional"), Some(v)) => args.push(json!(v)),
            (Some("named"), Some(v)) => {
                args.push(arg["name"].clone());
                args.push(json!(v));
            }
            _ if arg["isRequired"] == true => return None,
            _ => {}
        }
    }
    let mut inputs = Vec::new();
    let mut env = Map::new();
    for var in pick["environmentVariables"]
        .as_array()
        .into_iter()
        .flatten()
    {
        let name = env_name(&text(&var["name"], 80));
        if name.is_empty() || var["isRequired"] != true && var["isSecret"] != true {
            continue;
        }
        inputs.push(json!({ "name": name, "secret": var["isSecret"] == true, "about": text(&var["description"], 200) }));
        env.insert(name.clone(), json!(format!("${{{name}}}")));
    }
    let command = if pick["registryType"] == "npm" {
        "npx"
    } else {
        "uvx"
    };
    let mut definition = json!({ "type": "stdio", "command": command, "args": args });
    if !env.is_empty() {
        definition["env"] = Value::Object(env);
    }
    Some((definition, inputs))
}

fn slim(entry: &Value) -> Option<Value> {
    let server = &entry["server"];
    let id = text(&server["name"], 200);
    if id.is_empty() {
        return None;
    }
    let title = text(&server["title"], 120);
    let remotes = server["remotes"].as_array().cloned().unwrap_or_default();
    let packages = server["packages"].as_array().cloned().unwrap_or_default();
    let (definition, inputs) = remote(&remotes).or_else(|| package(&packages))?;
    let icon = server["icons"]
        .as_array()
        .into_iter()
        .flatten()
        .find_map(|i| https(&i["src"]));
    let name = short_name(&id, &title);
    Some(json!({
        "id": id,
        "title": if title.is_empty() { name.clone() } else { title },
        "name": name,
        "description": text(&server["description"], 300),
        "website": server["websiteUrl"].as_str().and_then(|_| https(&server["websiteUrl"])),
        "remote": definition["type"] != "stdio",
        "definition": definition,
        "inputs": inputs,
        "iconSource": icon,
    }))
}

fn icon_kind(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some("png");
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("jpg");
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some("gif");
    }
    if bytes.len() > 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        return Some("webp");
    }
    if bytes.starts_with(&[0, 0, 1, 0]) {
        return Some("ico");
    }
    let text = std::str::from_utf8(bytes).ok()?;
    let start = text.trim_start_matches('\u{feff}').trim_start();
    let svg = start.starts_with("<svg") || (start.starts_with("<?xml") && start.contains("<svg"));
    svg.then_some("svg")
}

fn hash(text: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in text.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

fn cached_icon(dir: &Path, source: &str) -> Option<String> {
    let base = hash(source);
    ICON_TYPES
        .iter()
        .map(|(ext, _)| format!("{base}.{ext}"))
        .find(|f| dir.join(f).is_file())
}

fn fetch_icon(dir: &Path, source: &str) -> Option<String> {
    if let Some(file) = cached_icon(dir, source) {
        return Some(file);
    }
    let bytes = crate::web::get_bytes(source, MAX_ICON, Duration::from_secs(6)).ok()?;
    let kind = icon_kind(&bytes)?;
    let file = format!("{}.{kind}", hash(source));
    fs::create_dir_all(dir).ok()?;
    crate::atomic::write(&dir.join(&file), &bytes, None).ok()?;
    Some(file)
}

fn with_icons(servers: &mut [Value]) {
    let Ok(dir) = cache_dir().map(|d| d.join("icons")) else {
        return;
    };
    let sources: Vec<Option<String>> = servers
        .iter()
        .map(|s| s["iconSource"].as_str().map(str::to_string))
        .collect();
    let files: Vec<Option<String>> = thread::scope(|scope| {
        let handles: Vec<_> = sources
            .iter()
            .map(|source| {
                let dir = &dir;
                scope.spawn(move || source.as_deref().and_then(|s| fetch_icon(dir, s)))
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().ok().flatten())
            .collect()
    });
    for (server, file) in servers.iter_mut().zip(files) {
        server["icon"] = file.map_or(Value::Null, |f| json!(format!("{ICON_PATH}{f}")));
    }
}

fn query_part(q: &str) -> String {
    q.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

fn fetch(q: &str) -> Result<Vec<Value>, String> {
    let mut url = format!("{SEARCH_URL}?version=latest&limit={LIMIT}");
    if !q.is_empty() {
        url.push_str(&format!("&search={}", query_part(q)));
    }
    let body = crate::web::get_text(&url, MAX_INDEX, Duration::from_secs(20))
        .map_err(|e| format!("cannot search the MCP registry: {e}"))?;
    let value: Value =
        serde_json::from_str(&body).map_err(|e| format!("cannot read the MCP registry: {e}"))?;
    let mut seen: Vec<String> = Vec::new();
    let mut servers: Vec<Value> = value["servers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(slim)
        .filter(|s| {
            let id = s["id"].as_str().unwrap_or_default().to_string();
            let fresh = !seen.contains(&id);
            seen.push(id);
            fresh
        })
        .collect();
    with_icons(&mut servers);
    Ok(servers)
}

pub fn search_json(q: &str, fresh: bool) -> Result<String, String> {
    let q: String = q.trim().to_lowercase().chars().take(80).collect();
    let file = cache_dir()?.join("index.json");
    let mut index: Map<String, Value> = fs::read_to_string(&file)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let saved = index.get(&q).cloned();
    let age = saved
        .as_ref()
        .and_then(|s| s["at"].as_u64())
        .map(|at| seconds_now().saturating_sub(at));
    if let Some(saved) = &saved
        && !fresh
        && age.is_some_and(|a| a < MAX_AGE)
    {
        return Ok(
            json!({ "servers": saved["servers"], "at": saved["at"], "cached": true }).to_string(),
        );
    }
    match fetch(&q) {
        Ok(servers) => {
            let at = seconds_now();
            index.insert(q, json!({ "at": at, "servers": servers }));
            while index.len() > KEEP_SEARCHES {
                let oldest = index
                    .iter()
                    .min_by_key(|(_, v)| v["at"].as_u64().unwrap_or(0))
                    .map(|(k, _)| k.clone());
                if let Some(oldest) = oldest {
                    index.remove(&oldest);
                }
            }
            let mut result = json!({ "servers": servers, "at": at, "cached": false });
            if let Some(dir) = file.parent()
                && let Err(e) = fs::create_dir_all(dir)
                    .map_err(|e| e.to_string())
                    .and_then(|()| save(&file, &Value::Object(index).to_string()))
            {
                result["saveError"] = json!(e);
            }
            Ok(result.to_string())
        }
        Err(e) => match saved {
            Some(saved) => Ok(json!({ "servers": saved["servers"], "at": saved["at"], "cached": true, "error": e }).to_string()),
            None => Err(e),
        },
    }
}

pub fn icon(path: &str) -> Option<(&'static str, Vec<u8>)> {
    let file = path.strip_prefix(ICON_PATH)?;
    let (base, ext) = file.split_once('.')?;
    if base.len() != 16 || !base.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let kind = ICON_TYPES.iter().find(|(e, _)| *e == ext)?.1;
    let bytes = fs::read(cache_dir().ok()?.join("icons").join(file)).ok()?;
    (icon_kind(&bytes) == Some(ext)).then_some((kind, bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_a_server_from_its_id() {
        assert_eq!(short_name("com.notion/mcp", ""), "notion");
        assert_eq!(short_name("com.notion/mcp", "Notion MCP"), "notion-mcp");
        assert_eq!(short_name("io.github.x/Linear_Server", ""), "linear-server");
    }

    #[test]
    fn turns_header_values_into_references() {
        let remotes = vec![
            json!({ "type": "streamable-http", "url": "https://a.example/mcp",
            "headers": [{ "name": "Authorization", "value": "Bearer {api_key}", "isSecret": true }] }),
        ];
        let (definition, inputs) = remote(&remotes).unwrap();
        assert_eq!(definition["headers"]["Authorization"], "Bearer ${API_KEY}");
        assert_eq!(inputs[0]["name"], "API_KEY");
        assert_eq!(inputs[0]["secret"], true);
        assert!(remote(&[json!({ "type": "sse", "url": "http://a.example" })]).is_none());
    }

    #[test]
    fn builds_a_package_command() {
        let packages = vec![
            json!({ "registryType": "npm", "identifier": "@a/b", "version": "1.2.0",
            "transport": { "type": "stdio" },
            "environmentVariables": [{ "name": "B_TOKEN", "isSecret": true }, { "name": "OPTIONAL" }] }),
        ];
        let (definition, inputs) = package(&packages).unwrap();
        assert_eq!(definition["args"], json!(["-y", "@a/b@1.2.0"]));
        assert_eq!(definition["env"]["B_TOKEN"], "${B_TOKEN}");
        assert_eq!(inputs.len(), 1);
        let shell = vec![
            json!({ "registryType": "npm", "identifier": "a; rm", "transport": { "type": "stdio" } }),
        ];
        assert!(package(&shell).is_none());
    }

    #[test]
    fn knows_icon_types_by_their_bytes() {
        assert_eq!(icon_kind(b"\x89PNG\r\n\x1a\nrest"), Some("png"));
        assert_eq!(icon_kind(b"<?xml version=\"1.0\"?><svg/>"), Some("svg"));
        assert_eq!(icon_kind(b"<html><script>"), None);
        assert!(icon("/mcp-icons/../x.png").is_none());
        assert!(icon("/mcp-icons/0123456789abcdef.exe").is_none());
    }
}
