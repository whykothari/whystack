use super::adapters::marketplaces::{MANIFESTS, MARKETPLACES, SKILL_HOMES};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use whystack_stack::Stack;
use whystack_stack::registry::{HOOKS, PLUGINS, SKILLS, registry_name_ok};
use whystack_stack::repo::is_plain_file;
use whystack_stack::stack_files::{check_name, names_in};
use whystack_stack::text_checks::frontmatter;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Plugin,
    Skill,
    Mcp,
}

impl Kind {
    pub fn read(text: &str) -> Result<Kind, String> {
        [Kind::Plugin, Kind::Skill, Kind::Mcp]
            .into_iter()
            .find(|k| k.text() == text)
            .ok_or_else(|| format!("{text} is not plugin, skill, or mcp"))
    }

    pub fn text(self) -> &'static str {
        match self {
            Kind::Plugin => "plugin",
            Kind::Skill => "skill",
            Kind::Mcp => "mcp",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub kind: Kind,
    pub name: String,
    pub version: Option<String>,
    pub description: String,
    pub from: Option<String>,
    pub folder: Option<String>,
    pub icon: Option<String>,
    pub brings: Vec<&'static str>,
}

pub struct Shape {
    pub name: Option<String>,
    pub marketplace: bool,
}

fn text_in(root: &Path, path: &str) -> Option<String> {
    let full = root.join(path);
    if is_plain_file(root, &full) { fs::read_to_string(full).ok() } else { None }
}

pub fn json_in(root: &Path, path: &str) -> Value {
    text_in(root, path).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

pub fn market(root: &Path) -> Value {
    MARKETPLACES.iter().map(|path| json_in(root, path)).find(|v| v["plugins"].is_array()).unwrap_or_default()
}

pub fn stack_shaped(root: &Path) -> bool {
    root.join("agents/stack.toml").is_file()
        || root.join("roles").is_dir()
        || (root.join(SKILLS).is_dir() && [PLUGINS, HOOKS, "mods"].iter().any(|d| root.join(d).is_dir()))
}

pub fn shape(root: &Path) -> Result<Shape, String> {
    let market = market(root);
    let name = market["name"].as_str().filter(|n| registry_name_ok(n)).map(str::to_string);
    let marketplace = !stack_shaped(root) && market["plugins"].is_array();
    if marketplace && name.is_none() {
        return Err("its marketplace file has no valid name".to_string());
    }
    if !marketplace && entries(root).is_empty() {
        return Err(format!(
            "it has no marketplace file, no SKILL.md, and nothing in {PLUGINS}/, {HOOKS}/, or mods/, so it is not a registry"
        ));
    }
    Ok(Shape { name, marketplace })
}

fn words(text: &str) -> String {
    let plain = serde_json::from_str::<String>(text.trim()).unwrap_or_else(|_| {
        let inside = text.trim().strip_prefix('\'').and_then(|t| t.strip_suffix('\''));
        inside.map_or_else(|| text.to_string(), |t| t.replace("''", "'"))
    });
    plain.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn servers(value: &Value) -> Vec<String> {
    let list = if value["mcpServers"].is_object() { &value["mcpServers"] } else { value };
    list.as_object()
        .into_iter()
        .flatten()
        .filter(|(_, v)| v["command"].is_string() || v["url"].is_string())
        .map(|(k, _)| k.clone())
        .collect()
}

pub fn source_folder(plugin: &Value) -> Option<String> {
    let source = &plugin["source"];
    if source["source"].as_str().is_some_and(|s| s != "local") {
        return None;
    }
    let path = source.as_str().or_else(|| source["path"].as_str())?;
    local_path(path)
}

pub fn local_path(path: &str) -> Option<String> {
    if matches!(path, "." | "./") {
        return Some(String::new());
    }
    let folder = path.trim_start_matches("./").trim_end_matches('/');
    let safe = folder.split('/').all(|p| {
        !p.is_empty()
            && p != "."
            && p != ".."
            && !p.eq_ignore_ascii_case(".git")
            && !p.contains(['*', '?', '[', '\\', '\n', '\r'])
    });
    safe.then(|| folder.to_string())
}

pub fn logo_of(manifest: &Value) -> Option<String> {
    let face = &manifest["interface"];
    [&face["logo"], &face["composerIcon"], &manifest["icon"]].into_iter().find_map(Value::as_str).and_then(local_path)
}

fn plugin_entries(root: &Path, out: &mut Vec<Entry>) {
    let own = stack_shaped(root);
    for plugin in market(root)["plugins"].as_array().into_iter().flatten() {
        let Some(name) = plugin["name"].as_str().filter(|n| registry_name_ok(n)) else {
            continue;
        };
        let folder = source_folder(plugin);
        if own && folder.as_deref().is_some_and(|f| f.starts_with("roles/")) {
            continue;
        }
        let file = |path: &str| folder.as_deref().map_or(Value::Null, |f| json_in(root, &format!("{f}/{path}")));
        let manifest = MANIFESTS.iter().map(|p| file(p)).find(Value::is_object).unwrap_or_default();
        let text = |key: &str| plugin[key].as_str().or_else(|| manifest[key].as_str()).map(words);
        let mut brought = servers(&plugin["mcpServers"]);
        brought.extend(["mcp.json", ".mcp.json"].iter().flat_map(|p| servers(&file(p))));
        brought.sort();
        brought.dedup();
        let logo = logo_of(&manifest);
        let icon = logo.zip(folder.as_deref()).map(|(p, f)| if f.is_empty() { p } else { format!("{f}/{p}") });
        let mut skills = Vec::new();
        if let Some(f) = &folder {
            skill_folders_in(root, format!("{f}/skills").trim_start_matches('/'), 2, &mut skills);
        }
        let hooks = !manifest["hooks"].is_null() || !file("hooks/hooks.json").is_null();
        let brings = [(!brought.is_empty(), "mcp"), (!skills.is_empty(), "skill"), (hooks, "hook")]
            .into_iter()
            .filter_map(|(has, kind)| has.then_some(kind))
            .collect();
        out.push(Entry {
            kind: Kind::Plugin,
            name: name.to_string(),
            version: text("version"),
            description: text("description").unwrap_or_default(),
            from: None,
            folder,
            icon,
            brings,
        });
        out.extend(brought.into_iter().map(|server| Entry {
            kind: Kind::Mcp,
            name: server,
            version: None,
            description: String::new(),
            from: Some(name.to_string()),
            folder: None,
            icon: None,
            brings: Vec::new(),
        }));
    }
}

const HOME_DEPTH: usize = 3;
const ANY_DEPTH: usize = 6;

pub(super) fn skill_folders_in(root: &Path, dir: &str, depth: usize, out: &mut Vec<String>) {
    for name in names_in(&root.join(dir)) {
        let folder = if dir.is_empty() { name } else { format!("{dir}/{name}") };
        if !fs::symlink_metadata(root.join(&folder)).is_ok_and(|m| m.is_dir()) || folder == "node_modules" {
            continue;
        }
        if is_plain_file(root, &root.join(&folder).join("SKILL.md")) {
            out.push(folder);
        } else if depth > 1 {
            skill_folders_in(root, &folder, depth - 1, out);
        }
    }
}

pub fn skill_folders(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    if is_plain_file(root, &root.join("SKILL.md")) {
        out.push(String::new());
    }
    for home in SKILL_HOMES {
        skill_folders_in(root, home, HOME_DEPTH, &mut out);
    }
    if out.is_empty() && !stack_shaped(root) && !market(root)["plugins"].is_array() {
        skill_folders_in(root, "", ANY_DEPTH, &mut out);
    }
    out
}

pub fn entries(root: &Path) -> Vec<Entry> {
    let mut out = Vec::new();
    plugin_entries(root, &mut out);
    for folder in skill_folders(root) {
        let Some(text) = text_in(root, &format!("{folder}/SKILL.md").trim_start_matches('/')) else { continue };
        let named = frontmatter(&text, "name");
        let name = folder.rsplit('/').next().filter(|n| !n.is_empty()).unwrap_or(named.trim()).to_string();
        if check_name(&name).is_err() || out.iter().any(|e: &Entry| e.kind == Kind::Skill && e.name == name) {
            continue;
        }
        let description = words(&frontmatter(&text, "description"));
        out.push(Entry {
            kind: Kind::Skill,
            name,
            version: None,
            description,
            from: None,
            folder: Some(folder),
            icon: None,
            brings: Vec::new(),
        });
    }
    out
}

impl Entry {
    fn in_stack(&self, stack: &Stack) -> bool {
        let has = |name: &str| stack.plugins().iter().any(|p| p.get("name").and_then(Value::as_str) == Some(name));
        match (self.kind, &self.from) {
            (Kind::Skill, _) => stack.root.join(SKILLS).join(&self.name).is_dir(),
            (_, Some(plugin)) => has(plugin),
            (_, None) => has(&self.name),
        }
    }

    pub fn to_json(&self, stack: &Stack, registry: &str) -> Value {
        json!({
            "kind": self.kind.text(), "name": self.name, "version": self.version, "description": self.description,
            "from": self.from, "inStack": self.in_stack(stack), "id": format!("{}@{registry}", self.name),
            "icon": self.icon.is_some(), "brings": self.brings,
        })
    }
}
