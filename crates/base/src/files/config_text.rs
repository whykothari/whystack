use crate::json_paths::pretty;
use crate::toml_text;
use serde_json::Value;
use std::path::Path;

pub fn is_toml(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "toml")
}

pub fn parse(path: &Path, text: &str) -> Option<Value> {
    if is_toml(path) {
        toml_text::parse(text).ok()
    } else if path.extension().is_some_and(|e| e == "json") {
        serde_json::from_str(text).ok()
    } else {
        None
    }
}

pub fn read(path: &Path, text: &str) -> Result<Value, String> {
    if is_toml(path) {
        toml_text::parse(text)
    } else {
        serde_json::from_str(text).map_err(|e| e.to_string())
    }
}

pub fn render(path: &Path, value: &Value) -> String {
    if is_toml(path) {
        toml_text::to_toml(value)
    } else {
        pretty(value)
    }
}
