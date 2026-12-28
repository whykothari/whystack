mod server_shape;

use crate::agents::{save, seconds_now};
use serde_json::{Map, Value, json};
pub use server_shape::env_name;
use server_shape::slim;
pub(crate) use server_shape::{https, text};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

const SEARCH_URL: &str = "https://registry.modelcontextprotocol.io/v0/servers";
const MAX_INDEX: u64 = 4 * 1024 * 1024;
const MAX_ICON: u64 = 256 * 1024;
const MAX_AGE: u64 = 24 * 60 * 60;
const KEEP_SEARCHES: usize = 40;
const LIMIT: usize = 100;
pub const ICON_PATH: &str = "/mcp-icons/";
const ICON_TYPES: [(&str, &str); 6] = [
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
    ("ico", "image/x-icon"),
    ("svg", "image/svg+xml"),
];

fn sources() -> &'static Mutex<BTreeMap<String, String>> {
    static SOURCES: OnceLock<Mutex<BTreeMap<String, String>>> = OnceLock::new();
    SOURCES.get_or_init(|| Mutex::new(BTreeMap::new()))
}

fn cache_dir() -> Result<PathBuf, String> {
    Ok(whystack_base::whystack_folders::state_dir()?.join("cache").join("mcp-registry"))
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

pub fn icon_type(bytes: &[u8]) -> Option<&'static str> {
    let ext = icon_kind(bytes)?;
    ICON_TYPES.iter().find(|(e, _)| *e == ext).map(|(_, kind)| *kind)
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
    ICON_TYPES.iter().map(|(ext, _)| format!("{base}.{ext}")).find(|f| dir.join(f).is_file())
}

fn fetch_icon(dir: &Path, source: &str) -> Option<String> {
    if let Some(file) = cached_icon(dir, source) {
        return Some(file);
    }
    let bytes = whystack_base::web_request::get_bytes(source, MAX_ICON, Duration::from_secs(6)).ok()?;
    let kind = icon_kind(&bytes)?;
    let file = format!("{}.{kind}", hash(source));
    fs::create_dir_all(dir).ok()?;
    whystack_base::safe_write::write(&dir.join(&file), &bytes, None).ok()?;
    Some(file)
}

fn with_icons(servers: &mut [Value]) {
    let dir = cache_dir().map(|d| d.join("icons")).ok();
    let mut known = sources().lock().unwrap_or_else(|e| e.into_inner());
    for server in servers.iter_mut() {
        let Some(source) = server["iconSource"].as_str().map(str::to_string) else {
            server["icon"] = Value::Null;
            continue;
        };
        let base = hash(&source);
        let file = dir.as_deref().and_then(|d| cached_icon(d, &source)).unwrap_or_else(|| base.clone());
        known.insert(base, source);
        server["icon"] = json!(format!("{ICON_PATH}{file}"));
    }
}

fn fetch(q: &str, cursor: &str) -> Result<(Vec<Value>, Value), String> {
    let mut url = format!("{SEARCH_URL}?version=latest&limit={LIMIT}");
    if !q.is_empty() {
        url.push_str(&format!("&search={}", whystack_base::web_request::query_part(q)));
    }
    if !cursor.is_empty() {
        url.push_str(&format!("&cursor={}", whystack_base::web_request::query_part(cursor)));
    }
    let body = whystack_base::web_request::get_text(&url, MAX_INDEX, Duration::from_secs(20))
        .map_err(|e| format!("cannot search the MCP registry: {e}"))?;
    let value: Value = serde_json::from_str(&body).map_err(|e| format!("cannot read the MCP registry: {e}"))?;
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
    Ok((servers, value["metadata"]["nextCursor"].clone()))
}

pub fn search_json(q: &str, cursor: &str, fresh: bool) -> Result<String, String> {
    let q: String = q.trim().to_lowercase().chars().take(80).collect();
    if !cursor.is_empty() {
        let (servers, next) = fetch(&q, cursor)?;
        return Ok(json!({ "servers": servers, "next": next }).to_string());
    }
    let file = cache_dir()?.join("index.json");
    let mut index: Map<String, Value> =
        fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let saved = index.get(&q).cloned();
    let age = saved.as_ref().and_then(|s| s["at"].as_u64()).map(|at| seconds_now().saturating_sub(at));
    if let Some(saved) = &saved
        && !fresh
        && age.is_some_and(|a| a < MAX_AGE)
    {
        let mut servers = saved["servers"].as_array().cloned().unwrap_or_default();
        with_icons(&mut servers);
        return Ok(json!({ "servers": servers, "next": saved["next"], "at": saved["at"], "cached": true }).to_string());
    }
    match fetch(&q, "") {
        Ok((servers, next)) => {
            let at = seconds_now();
            index.insert(q, json!({ "at": at, "servers": servers, "next": next }));
            while index.len() > KEEP_SEARCHES {
                let oldest = index.iter().min_by_key(|(_, v)| v["at"].as_u64().unwrap_or(0)).map(|(k, _)| k.clone());
                if let Some(oldest) = oldest {
                    index.remove(&oldest);
                }
            }
            let mut result = json!({ "servers": servers, "next": next, "at": at, "cached": false });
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
            Some(saved) => {
                Ok(json!({ "servers": saved["servers"], "at": saved["at"], "cached": true, "error": e }).to_string())
            }
            None => Err(e),
        },
    }
}

pub fn icon(path: &str) -> Option<(&'static str, Vec<u8>)> {
    let asked = path.strip_prefix(ICON_PATH)?;
    let dir = cache_dir().ok()?.join("icons");
    let file = if asked.contains('.') {
        asked.to_string()
    } else {
        let source = sources().lock().unwrap_or_else(|e| e.into_inner()).get(asked).cloned()?;
        fetch_icon(&dir, &source)?
    };
    let (base, ext) = file.split_once('.')?;
    if base.len() != 16 || !base.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let kind = ICON_TYPES.iter().find(|(e, _)| *e == ext)?.1;
    let bytes = fs::read(dir.join(&file)).ok()?;
    (icon_kind(&bytes) == Some(ext)).then_some((kind, bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_icon_types_by_their_bytes() {
        assert_eq!(icon_kind(b"\x89PNG\r\n\x1a\nrest"), Some("png"));
        assert_eq!(icon_kind(b"<?xml version=\"1.0\"?><svg/>"), Some("svg"));
        assert_eq!(icon_kind(b"<html><script>"), None);
        assert!(icon("/mcp-icons/../x.png").is_none());
        assert!(icon("/mcp-icons/0123456789abcdef.exe").is_none());
    }
}
