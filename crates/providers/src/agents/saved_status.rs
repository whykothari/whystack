use super::*;

pub fn seconds_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or_default()
}

pub fn cache_file() -> Result<PathBuf, String> {
    Ok(state_dir()?.join("providers.json"))
}

pub fn keep_last_good(row: &mut Value, last: Option<&Value>) {
    let Some(last) = last else { return };
    let checked = |r: &Value| matches!(r["auth"]["state"].as_str(), Some("signed_in" | "signed_out"));
    let failed = row["auth"]["state"] == "unknown" && checks_login(row["id"].as_str().unwrap_or(""));
    if failed && checked(last) && last["retained"] != true && row["path"] == last["path"] {
        row["auth"] = last["auth"].clone();
        row["retained"] = json!(true);
        row["status"] = json!("warning");
        row["message"] = json!("The last sign-in check failed. This shows the result of the check before it.");
    }
}

pub fn save(path: &Path, text: &str) -> Result<(), String> {
    save_with(path, text, None)
}

pub fn save_with(path: &Path, text: &str, mode: Option<u32>) -> Result<(), String> {
    save_bytes(path, text.as_bytes(), mode)
}

pub(super) fn save_bytes(path: &Path, bytes: &[u8], mode: Option<u32>) -> Result<(), String> {
    let dir = path.parent().ok_or("the cache file has no folder")?;
    fs::create_dir_all(dir).map_err(|e| format!("cannot make {}: {e}", short(dir)))?;
    whystack_base::safe_write::write(path, bytes, mode).map_err(|e| format!("cannot save {}: {e}", short(path)))
}

pub fn load(path: &Path) -> Option<Value> {
    fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok())
}

pub fn saved() -> Option<Value> {
    load(&cache_file().ok()?)
}

pub fn cached_result(
    file: &Path,
    fresh: bool,
    count: impl FnOnce() -> Result<Value, String>,
) -> Result<String, String> {
    if !fresh && let Some(mut saved) = load(file) {
        saved["cached"] = json!(true);
        return Ok(saved.to_string());
    }
    let mut result = count()?;
    result["readAt"] = json!(seconds_now());
    if let Err(e) = save(file, &result.to_string()) {
        result["saveError"] = json!(e);
    }
    result["cached"] = json!(false);
    Ok(result.to_string())
}
