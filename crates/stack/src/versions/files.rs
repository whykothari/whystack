use super::numbers::{Level, manifest_without_version, skill_without_version};
use crate::plugins::MANIFESTS;
use crate::stack_files::{strings, toml_json};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use whystack_base::file_hash::sha256;

pub type Files = BTreeMap<String, String>;

const SKIP: [&str; 4] = [".DS_Store", ".git", "node_modules", "__pycache__"];

fn walk(top: &Path, dir: &Path, skip: &str, out: &mut Vec<String>) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if SKIP.contains(&name.as_str()) || (dir == top && name == skip) {
            continue;
        }
        let path = entry.path();
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => walk(top, &path, skip, out),
            Ok(kind) if kind.is_file() => {
                if let Ok(rel) = path.strip_prefix(top) {
                    out.push(rel.display().to_string());
                }
            }
            _ => {}
        }
    }
}

fn servers(text: &str, out: &mut Files) {
    let value: Value = serde_json::from_str(text).unwrap_or_default();
    for name in value["mcpServers"].as_object().into_iter().flatten().map(|(name, _)| name) {
        out.insert(format!("#server/{name}"), String::new());
    }
}

pub fn read(dir: &Path, kind: &str, name: &str) -> Files {
    let mut paths = Vec::new();
    walk(dir, dir, if kind == "role" { "skills" } else { "" }, &mut paths);
    let mut out = Files::new();
    for path in paths {
        let bytes = fs::read(dir.join(&path)).unwrap_or_default();
        let text = String::from_utf8_lossy(&bytes);
        let sum = if kind == "skill" && path == "SKILL.md" {
            sha256(skill_without_version(&text).as_bytes())
        } else if kind != "skill" && MANIFESTS.contains(&path.as_str()) {
            servers(&text, &mut out);
            sha256(manifest_without_version(&text).as_bytes())
        } else {
            if ["mcp.json", ".mcp.json"].contains(&path.as_str()) {
                servers(&text, &mut out);
            }
            sha256(&bytes)
        };
        out.insert(path, sum);
    }
    if kind == "role" {
        let config = toml_json(&dir.join(format!("{name}.toml"))).unwrap_or_default();
        for key in ["skills", "inherit", "plugins"] {
            for entry in strings(&config[key]) {
                out.insert(format!("#{key}/{entry}"), String::new());
            }
        }
    }
    out
}

pub fn level(old: &Files, new: &Files) -> Option<Level> {
    if old.keys().any(|path| !new.contains_key(path)) {
        Some(Level::Major)
    } else if new.keys().any(|path| !old.contains_key(path)) {
        Some(Level::Minor)
    } else {
        (old != new).then_some(Level::Patch)
    }
}
