use super::*;
use std::fs;

pub fn tool_sizes(status: &[Value]) -> serde_json::Map<String, Value> {
    status
        .iter()
        .filter_map(|server| {
            let name = server["name"].as_str()?;
            let tools = server["tools"].as_object().filter(|t| !t.is_empty())?;
            let bytes: usize = tools.values().map(|t| t.to_string().len()).sum();
            let names: usize = tools.keys().map(|k| k.len() + 1).sum();
            Some((name.to_string(), json!({ "tools": tools.len(), "bytes": bytes, "names": names })))
        })
        .collect()
}

pub const SIZES: &str = "mcp-tool-sizes.json";
pub const SIZES_VERSION: u64 = 4;
pub static SIZES_LOCK: Mutex<()> = Mutex::new(());

pub type Sizes = serde_json::Map<String, Value>;

pub fn fingerprint(server: &Value) -> String {
    let t = if server["transport"].is_object() { &server["transport"] } else { server };
    let shape = match t["url"].as_str() {
        Some(url) => json!({ "url": url }),
        None => {
            json!({ "command": t["command"].as_str().unwrap_or_default(), "args": t["args"].as_array().cloned().unwrap_or_default() })
        }
    };
    whystack_base::file_hash::hash_of(&Some(shape.to_string())).unwrap_or_default()
}

pub fn current_sizes(saved: Option<Value>) -> Sizes {
    let Some(saved) = saved.filter(|v| v["version"].as_u64() == Some(SIZES_VERSION)) else {
        return Sizes::new();
    };
    let valid = |size: &Value| size["names"].is_u64() && size["bytes"].is_u64();
    saved["servers"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(name, prints)| {
            let kept: Sizes =
                prints.as_object()?.iter().filter(|(_, s)| valid(s)).map(|(f, s)| (f.clone(), s.clone())).collect();
            (!kept.is_empty()).then(|| (name.clone(), Value::Object(kept)))
        })
        .collect()
}

pub fn keep_sizes(status: &[Value], list: &[Value]) {
    let found = tool_sizes(status);
    let Ok(dir) = state_dir() else { return };
    let _lock = SIZES_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let path = dir.join(SIZES);
    let saved = load(&path);
    if found.is_empty() && saved.as_ref().is_none_or(|v| v["version"].as_u64() == Some(SIZES_VERSION)) {
        return;
    }
    let prints: HashMap<&str, String> =
        list.iter().filter_map(|s| Some((s["name"].as_str()?, fingerprint(s)))).collect();
    let mut all = current_sizes(saved);
    for (name, mut size) in found {
        size["at"] = json!(seconds_now());
        let print = prints.get(name.as_str()).cloned().unwrap_or_default();
        all.entry(name).or_insert_with(|| json!({}))[print] = size;
    }
    let saved = json!({ "version": SIZES_VERSION, "servers": all });
    let _ = save_with(&path, &saved.to_string(), None);
}

pub fn stack_prints(root: &Path) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for tool in fs::read_dir(root.join(whystack_stack::registry::PLUGINS)).into_iter().flatten().flatten() {
        let text = fs::read_to_string(tool.path().join("mcp.json")).unwrap_or_default();
        let parsed: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        for (name, server) in parsed["mcpServers"].as_object().into_iter().flatten() {
            out.insert(name.clone(), fingerprint(server));
        }
    }
    out
}

pub fn pick_sizes(all: &Sizes, want: &HashMap<String, String>) -> Sizes {
    all.iter()
        .filter_map(|(name, prints)| {
            let prints = prints.as_object()?;
            let size = want
                .get(name)
                .and_then(|p| prints.get(p))
                .or_else(|| prints.values().max_by_key(|s| s["at"].as_u64().unwrap_or(0)))?;
            let mut size = size.clone();
            size.as_object_mut()?.remove("at");
            Some((name.clone(), size))
        })
        .collect()
}

pub fn sizes_json() -> Result<String, String> {
    let all = current_sizes(load(&state_dir()?.join(SIZES)));
    let want = whystack_stack::find_stack::stack().map(|root| stack_prints(&root)).unwrap_or_default();
    Ok(Value::Object(pick_sizes(&all, &want)).to_string())
}
