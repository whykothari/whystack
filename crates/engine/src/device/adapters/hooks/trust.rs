use super::*;
use std::io::{self, Read, Write};
use whystack_base::file_hash::Sha256Writer;

pub(super) fn trusted_hash(event: &str, matcher: Option<&str>, raw: &Value) -> Option<String> {
    let timeout = raw["timeout"].as_u64();
    let timeout = match event {
        "session_end" | "interrupt" => timeout.unwrap_or(1).clamp(1, 3),
        _ => timeout.unwrap_or(600).max(1),
    };
    let mcp = raw["type"] == "mcp_tool";
    let mut handler = match raw["type"].as_str().unwrap_or("command") {
        "command" => {
            json!({"type":"command","command":raw["command"].as_str()?,"async":raw["async"].as_bool().unwrap_or(false)})
        }
        "mcp_tool" => {
            json!({"type":"mcp_tool","server":raw["server"],"tool":raw["tool"],"input":raw.get("input").cloned().unwrap_or(json!({}))})
        }
        _ => return None,
    };
    handler["timeout"] = json!(timeout);
    for key in ["statusMessage", "onFailure"] {
        if !raw[key].is_null() {
            handler[key] = raw[key].clone();
        }
    }
    if raw["includeWorkspaceRoots"] == true {
        handler["includeWorkspaceRoots"] = json!(true);
    }
    if matches!(event, "pre_tool_use" | "post_tool_use" | "session_start" | "user_prompt_submit" | "subagent_start")
        && let Some(limit) = raw["additionalContextLimit"].as_u64()
        && limit != 2500
    {
        handler["additionalContextLimit"] = json!(if mcp && !(1..=10000).contains(&limit) { 10000 } else { limit });
    }
    let mut identity = json!({"event_name":event,"hooks":[handler]});
    if !matches!(event, "pre_model_request" | "post_model_request" | "user_prompt_submit" | "stop" | "interrupt")
        && let Some(pattern) = matcher
    {
        identity["matcher"] = json!(pattern);
    }
    identity.sort_all_objects();
    Some(format!("sha256:{}", sha256(identity.to_string().as_bytes())))
}

pub(super) fn state(config: &Value, prefix: &str, entry: &Entry, bundle: Option<&str>) -> &'static str {
    let (key, hash) = identity(prefix, entry);
    let record = &config["hooks"]["state"][key];
    if record["enabled"] == false {
        return "off";
    }
    if hash.is_none()
        || hash.as_deref() != record["trusted_hash"].as_str()
        || record["trusted_content_hash"].as_str().is_some_and(|saved| Some(saved) != bundle)
    {
        "not trusted"
    } else {
        "runs"
    }
}

pub(super) fn identity(prefix: &str, entry: &Entry) -> (String, Option<String>) {
    let event = entry.event().chars().enumerate().fold(String::new(), |mut key, (i, c)| {
        if i > 0 && c.is_ascii_uppercase() {
            key.push('_');
        }
        key.push(c.to_ascii_lowercase());
        key
    });
    let key = format!("{prefix}:{event}:{}:{}", entry.group, entry.index);
    (key, trusted_hash(&event, entry.data["matcher"].as_str(), &entry.data["raw"]))
}

pub(super) fn fingerprint(root: &Path) -> io::Result<String> {
    let mut hash = Sha256Writer::default();
    hash.write_all(b"codex-plugin-bundle-v1")?;
    let mut pending = vec![root.to_owned()];
    while let Some(path) = pending.pop() {
        let relative = path.strip_prefix(root).map_err(io::Error::other)?;
        let name = relative.file_name().unwrap_or_default().to_string_lossy();
        if matches!(name.as_ref(), "__pycache__" | ".venv") || name.ends_with(".pyc") || name.ends_with(".egg-info") {
            continue;
        }
        let bytes = relative.as_os_str().as_encoded_bytes();
        hash.write_all(&(bytes.len() as u64).to_le_bytes())?;
        hash.write_all(bytes)?;
        let meta = path.symlink_metadata()?;
        if meta.is_dir() {
            hash.write_all(b"directory")?;
            let mut children = fs::read_dir(&path)?.collect::<io::Result<Vec<_>>>()?;
            children.sort_by_key(fs::DirEntry::file_name);
            pending.extend(children.into_iter().rev().map(|e| e.path()));
        } else if meta.is_file() {
            hash.write_all(b"file")?;
            hash.write_all(&meta.len().to_le_bytes())?;
            let mut file = fs::File::open(path)?.take(meta.len().saturating_add(1));
            if io::copy(&mut file, &mut hash)? != meta.len() {
                return Err(io::Error::other("plugin changed during read"));
            }
        } else {
            return Err(io::Error::other("unsupported plugin file type"));
        }
    }
    Ok(format!("sha256:{}", hash.finish()))
}

pub(super) fn grant(text: &mut String, item: &Value) -> Result<(), String> {
    let mut records = BTreeMap::new();
    let mut bundles = BTreeMap::new();
    for source in item["_sources"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|v| v["agent"] == "codex" && v.get("saved").is_none() && v["source"] != "stack")
    {
        if let Some(root) = source["root"].as_str() {
            if !bundles.contains_key(root) {
                bundles.insert(root, fingerprint(Path::new(root)).map_err(|e| e.to_string())?);
            }
            let hash = source["hash"].as_str().ok_or("unsupported hook type")?;
            records.insert(source["key"].as_str().unwrap().to_owned(), (hash.to_owned(), Some(bundles[root].clone())));
        } else {
            let entry = Entry {
                data: source["data"].clone(),
                group: source["group"].as_u64().unwrap() as usize,
                index: source["index"].as_u64().unwrap() as usize,
            };
            let (key, hash) = identity(source["file"].as_str().unwrap(), &entry);
            records.insert(key, (hash.ok_or("unsupported hook type")?, None));
        }
    }
    if records.is_empty() {
        return Err("no Codex hook to trust".into());
    }
    super::super::codex::hook_trust::update(text, records)
}
