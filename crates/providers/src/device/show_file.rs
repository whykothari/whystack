use super::*;
use whystack_projects::files::MAX_TEXT;

const MASK: &str = "•••";
const SECRET_WORDS: [&str; 8] = ["token", "secret", "password", "passwd", "credential", "cookie", "api_key", "apikey"];
const SECRET_TABLES: [&str; 4] = ["env", "headers", "http_headers", "args"];

fn secret_key(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    key.ends_with("key") || SECRET_WORDS.iter().any(|word| key.contains(word)) || about_auth(&key)
}

fn about_auth(key: &str) -> bool {
    key.split(|c: char| !c.is_ascii_alphanumeric())
        .any(|word| word.contains("auth") && (!word.starts_with("author") || word.starts_with("authoriz")))
}

fn is_count(key: &str, value: &Value) -> bool {
    value.is_number() && key.to_ascii_lowercase().ends_with("tokens")
}

fn plain_url(text: &str) -> Option<String> {
    let (scheme, rest) = text.split_once("://").filter(|(scheme, _)| matches!(*scheme, "http" | "https"))?;
    let base = rest.split(['?', '#']).next().unwrap_or(rest);
    let (host, path) = base.split_once('/').map_or((base, None), |(host, path)| (host, Some(path)));
    let host = host.rsplit('@').next().unwrap_or(host);
    let clean = format!("{scheme}://{host}{}", path.map(|p| format!("/{p}")).unwrap_or_default());
    (clean != text).then_some(clean)
}

fn mask(value: &mut Value, hide: bool) -> bool {
    match value {
        Value::Object(map) => {
            let mut masked = false;
            for (key, value) in map {
                let table = SECRET_TABLES.contains(&key.as_str());
                masked |= mask(value, hide || table || secret_key(key) && !is_count(key, value));
            }
            masked
        }
        Value::Array(list) => list.iter_mut().fold(false, |masked, value| mask(value, hide) | masked),
        Value::String(text) if hide => {
            *text = MASK.to_string();
            true
        }
        Value::Number(_) if hide => {
            *value = json!(MASK);
            true
        }
        Value::String(text) => match plain_url(text) {
            Some(clean) => {
                *text = clean;
                true
            }
            None => false,
        },
        _ => false,
    }
}

pub fn masked_text(path: &str, text: &str) -> Option<(String, bool)> {
    let toml = path.ends_with(".toml");
    let mut value: Value = if toml { toml::from_str(text).ok()? } else { serde_json::from_str(text).ok()? };
    if !mask(&mut value, false) {
        return Some((text.to_string(), false));
    }
    let shown =
        if toml { whystack_base::toml_text::to_toml(&value) } else { serde_json::to_string_pretty(&value).ok()? };
    Some((shown, true))
}

pub fn read(home: &Path, files: &[Value], path: &str) -> Result<Value, String> {
    let file = files.iter().find(|f| f["id"] == path).ok_or("the path is not an agent file on this page")?;
    let full = home.join(path.trim_start_matches("~/"));
    let real = full.canonicalize().map_err(|e| format!("cannot read {path}: {e}"))?;
    let answer = |text: Option<String>, masked: bool, note: Option<&str>| json!({ "path": path, "link": file["link"], "text": text, "masked": masked, "editable": text.is_some() && !masked, "note": note });
    if !real.starts_with(home.canonicalize().map_err(|e| e.to_string())?) {
        return Ok(answer(None, false, Some("This file links outside your home folder, so whystack doesn’t open it.")));
    }
    if fs::metadata(&real).map_err(|e| e.to_string())?.len() > MAX_TEXT {
        return Ok(answer(None, false, Some("This file is too large to show.")));
    }
    let bytes = fs::read(&real).map_err(|e| format!("cannot read {path}: {e}"))?;
    let Ok(text) = String::from_utf8(bytes) else {
        return Ok(answer(None, false, Some("This file isn’t text.")));
    };
    let data = [".json", ".toml"].iter().any(|end| path.ends_with(end));
    let in_folder = file["kind"] == "stack" || file["kind"] == "setup";
    if path.ends_with(".md") || in_folder && !data {
        return Ok(answer(Some(text), false, None));
    }
    Ok(match masked_text(path, &text) {
        Some((shown, masked)) => answer(Some(shown), masked, None),
        None => answer(None, false, Some("whystack can’t read the format of this file, so it could hold secrets.")),
    })
}

pub fn editable(home: &Path, files: &[Value], path: &str) -> Result<(PathBuf, String), String> {
    let file = read(home, files, path)?;
    if file["editable"] != true {
        return Err(format!("whystack can’t change {path} here, because it hides part of the file"));
    }
    let real = home.join(path.trim_start_matches("~/")).canonicalize().map_err(|e| e.to_string())?;
    let text = fs::read_to_string(&real).map_err(|e| format!("cannot read {path}: {e}"))?;
    Ok((real, text))
}
