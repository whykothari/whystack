use super::adapters::marketplaces::{MANIFESTS, MARKETPLACES};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use whystack_stack::Stack;
use whystack_stack::registry::{MCP, PLUGINS, SKILLS, registry_name_ok};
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

#[derive(Debug)]
pub struct Entry {
    pub kind: Kind,
    pub name: String,
    pub version: Option<String>,
    pub description: String,
    pub from: Option<String>,
    pub folder: Option<String>,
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
    [PLUGINS, SKILLS, MCP].iter().any(|d| root.join(d).is_dir())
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
            "it has no marketplace file, and nothing in {PLUGINS}/, {SKILLS}/, {MCP}/, or skills/, so it is not a registry"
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
    let folder = path.trim_start_matches("./").trim_end_matches('/');
    let safe = !folder.starts_with('/') && folder.split('/').all(|p| p != ".." && p != ".git");
    safe.then(|| folder.to_string())
}

fn plugin_entries(root: &Path, out: &mut Vec<Entry>) {
    let own = stack_shaped(root);
    for plugin in market(root)["plugins"].as_array().into_iter().flatten() {
        let Some(name) = plugin["name"].as_str().filter(|n| registry_name_ok(n)) else {
            continue;
        };
        let folder = source_folder(plugin);
        let copied = [PLUGINS, "mods"].iter().any(|top| folder.as_deref() == Some(format!("{top}/{name}").as_str()));
        if own && !copied {
            continue;
        }
        let file = |path: &str| folder.as_deref().map_or(Value::Null, |f| json_in(root, &format!("{f}/{path}")));
        let manifest = MANIFESTS.iter().map(|p| file(p)).find(Value::is_object).unwrap_or_default();
        let text = |key: &str| plugin[key].as_str().or_else(|| manifest[key].as_str()).map(words);
        let mut brought = servers(&plugin["mcpServers"]);
        brought.extend(["mcp.json", ".mcp.json"].iter().flat_map(|p| servers(&file(p))));
        brought.sort();
        brought.dedup();
        out.push(Entry {
            kind: Kind::Plugin,
            name: name.to_string(),
            version: text("version"),
            description: text("description").unwrap_or_default(),
            from: None,
            folder,
        });
        out.extend(brought.into_iter().map(|server| Entry {
            kind: Kind::Mcp,
            name: server,
            version: None,
            description: String::new(),
            from: Some(name.to_string()),
            folder: None,
        }));
    }
}

pub fn entries(root: &Path) -> Vec<Entry> {
    let mut out = Vec::new();
    plugin_entries(root, &mut out);
    let top = if stack_shaped(root) { SKILLS } else { "skills" };
    for name in names_in(&root.join(top)).into_iter().filter(|n| check_name(n).is_ok()) {
        let folder = format!("{top}/{name}");
        if let Some(text) = text_in(root, &format!("{folder}/SKILL.md")) {
            let description = words(&frontmatter(&text, "description"));
            out.push(Entry { kind: Kind::Skill, name, version: None, description, from: None, folder: Some(folder) });
        }
    }
    for file in names_in(&root.join(MCP)) {
        let Some(name) = file.strip_suffix(".json").filter(|n| check_name(n).is_ok()) else {
            continue;
        };
        if servers(&json_in(root, &format!("{MCP}/{file}"))) == [name] {
            let (name, description) = (name.to_string(), String::new());
            out.push(Entry { kind: Kind::Mcp, name, version: None, description, from: None, folder: None });
        }
    }
    out
}

impl Entry {
    fn in_stack(&self, stack: &Stack) -> bool {
        let has = |name: &str| stack.plugins().iter().any(|p| p.get("name").and_then(Value::as_str) == Some(name));
        match (self.kind, &self.from) {
            (Kind::Skill, _) => stack.root.join(SKILLS).join(&self.name).is_dir(),
            (Kind::Plugin, _) => has(&self.name),
            (Kind::Mcp, Some(plugin)) => has(plugin),
            (Kind::Mcp, None) => stack.root.join(MCP).join(format!("{}.json", self.name)).is_file(),
        }
    }

    pub fn to_json(&self, stack: &Stack, registry: &str) -> Value {
        json!({
            "kind": self.kind.text(), "name": self.name, "version": self.version, "description": self.description,
            "from": self.from, "inStack": self.in_stack(stack), "id": format!("{}@{registry}", self.name),
        })
    }
}
