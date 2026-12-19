use super::adapters::marketplaces::MANIFESTS;
use super::copy_entry::page;
use super::git_copy::{copy_of, record_of};
use super::read_entries::{Entry, Kind, entries, json_in, local_path, logo_of, market, skill_folders_in};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use whystack_stack::registry::{HOOKS, PLUGINS};
use whystack_stack::repo::is_plain_file;
use whystack_stack::stack_files::check_name;
use whystack_stack::text_checks::frontmatter;

const MAX_TEXT: usize = 20_000;
const MAX_ICON: u64 = 2 * 1024 * 1024;
pub const ICON_PATH: &str = "/registry-icons/";
const STACK_ICON_PATH: &str = "/stack-icons/";

fn locate(registry: &str, kind: Kind, name: &str) -> Result<(PathBuf, Entry, String), String> {
    let row = super::find(registry)?;
    let copy = copy_of(&row).ok_or_else(|| format!("whystack has no copy of {registry} yet"))?;
    let entry = entries(&copy)
        .into_iter()
        .find(|e| e.kind == kind && e.name == name && e.from.is_none())
        .ok_or_else(|| format!("{registry} has no {} named {name}", kind.text()))?;
    let link = record_of(&row).commit.and_then(|c| page(&row.url, entry.folder.as_deref().unwrap_or_default(), &c));
    Ok((copy, entry, link.unwrap_or_default()))
}

fn https(value: &Value) -> Option<&str> {
    value.as_str().filter(|u| u.starts_with("https://"))
}

fn text_of(root: &Path, path: &str) -> String {
    let full = root.join(path);
    let text = if is_plain_file(root, &full) { fs::read_to_string(full).unwrap_or_default() } else { String::new() };
    text.chars().take(MAX_TEXT).collect()
}

fn skills_in(root: &Path, folder: &str) -> Vec<Value> {
    let mut found = Vec::new();
    skill_folders_in(root, &format!("{folder}/skills").trim_start_matches('/'), 2, &mut found);
    found
        .iter()
        .map(|f| {
            let text = text_of(root, &format!("{f}/SKILL.md"));
            json!({ "name": f.rsplit('/').next(), "description": frontmatter(&text, "description").trim() })
        })
        .collect()
}

pub fn entry_json(registry: &str, kind: &str, name: &str) -> Result<String, String> {
    let kind = Kind::read(kind)?;
    let (copy, entry, link) = locate(registry, kind, name)?;
    let folder = entry.folder.clone().unwrap_or_default();
    let servers: Vec<String> =
        entries(&copy).into_iter().filter(|e| e.from.as_deref() == Some(name)).map(|e| e.name).collect();
    let mut answer = json!({
        "name": entry.name, "kind": kind.text(), "version": entry.version, "description": entry.description,
        "icon": entry.icon.is_some(), "page": link, "servers": servers,
    });
    if kind == Kind::Skill {
        answer["text"] = json!(text_of(&copy, &format!("{folder}/SKILL.md").trim_start_matches('/')));
        return Ok(answer.to_string());
    }
    let plugin = market(&copy)["plugins"].as_array().into_iter().flatten().find(|p| p["name"] == name).cloned();
    let plugin = plugin.unwrap_or_default();
    let file = |p: &str| json_in(&copy, &format!("{folder}/{p}").trim_start_matches('/'));
    let manifest = MANIFESTS.iter().map(|p| file(p)).find(Value::is_object).unwrap_or_default();
    let face = &manifest["interface"];
    let pick =
        |keys: &[&Value]| keys.iter().find_map(|v| v.as_str().filter(|t| !t.trim().is_empty())).map(str::to_string);
    answer["about"] = json!(pick(&[&face["longDescription"], &plugin["description"], &manifest["description"]]));
    answer["author"] = json!(pick(&[&plugin["author"]["name"], &manifest["author"]["name"], &face["developerName"]]));
    answer["homepage"] =
        json!([&plugin["homepage"], &manifest["homepage"], &face["websiteURL"]].into_iter().find_map(https));
    answer["category"] = json!(pick(&[&plugin["category"], &face["category"]]));
    answer["skills"] = json!(skills_in(&copy, &folder));
    Ok(answer.to_string())
}

fn icon_file(root: &Path, file: &Path) -> Option<(&'static str, Vec<u8>)> {
    if !is_plain_file(root, file) || fs::metadata(file).ok()?.len() > MAX_ICON {
        return None;
    }
    let bytes = fs::read(file).ok()?;
    Some((whystack_providers::mcp_servers::public_registry::icon_type(&bytes)?, bytes))
}

fn stack_icon(name: &str) -> Option<(&'static str, Vec<u8>)> {
    check_name(name).ok()?;
    let root = whystack_stack::find_stack::stack().ok()?;
    [PLUGINS, HOOKS, "mods"].iter().find_map(|dir| {
        let folder = format!("{dir}/{name}");
        let manifest = MANIFESTS.iter().map(|p| json_in(&root, &format!("{folder}/{p}"))).find(Value::is_object)?;
        icon_file(&root, &root.join(&folder).join(logo_of(&manifest)?))
    })
}

pub fn icon(path: &str) -> Option<(&'static str, Vec<u8>)> {
    if let Some(name) = path.strip_prefix(STACK_ICON_PATH) {
        return stack_icon(name);
    }
    let (registry, name) = path.strip_prefix(ICON_PATH)?.split_once('/')?;
    let (copy, entry, _) = locate(registry, Kind::Plugin, name).ok()?;
    icon_file(&copy, &copy.join(local_path(entry.icon.as_deref()?)?))
}
