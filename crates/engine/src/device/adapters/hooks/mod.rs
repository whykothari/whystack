mod agents;
mod changes;
mod checks;
mod compatibility;
mod edit;
mod facts;
pub(crate) mod import;
mod live;
mod managed;
mod plugins;
mod related;
mod save;
#[cfg(test)]
mod tests;
mod trust;
mod write;
pub use write::post;

use super::{DeviceAdapter, claude::Claude, codex::Codex};
use crate::mode::project_modes;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};
use whystack_base::{config_text, database, file_hash::sha256, whystack_folders};
use whystack_projects::project::file_name;
use whystack_providers::agents::connected_agents;
use whystack_stack::find_stack;

struct Entry {
    data: Value,
    group: usize,
    index: usize,
}
impl Entry {
    fn event(&self) -> &str {
        self.data["event"].as_str().unwrap_or_default()
    }
    fn command(&self) -> &str {
        self.data["command"].as_str().unwrap_or_default()
    }
    fn name(&self) -> String {
        let raw = |key: &str| self.data["raw"][key].as_str().unwrap_or_default();
        let or = |name: &str, other: &str| if name.is_empty() { other } else { name }.to_owned();
        match self.data["type"].as_str() {
            Some("prompt") => "Prompt".to_owned(),
            Some("agent") => "Agent".to_owned(),
            Some("mcp_tool") => or(raw("tool"), "Tool"),
            Some("http") => {
                let rest = raw("url").split_once("://").map_or("", |(_, rest)| rest);
                let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
                or(host.rsplit('@').next().unwrap_or_default(), "URL")
            }
            _ => checks::name(self.command()),
        }
    }
    fn key(&self, source: &str, project: Option<&Path>) -> String {
        let mut raw = self.data["raw"].clone();
        if raw["type"].is_null() {
            raw["type"] = json!("command");
        }
        raw.sort_all_objects();
        json!([source, project, self.event(), self.data["matcher"].as_str().unwrap_or_default(), raw]).to_string()
    }
}

#[derive(Default)]
struct Errors(Vec<String>, BTreeMap<PathBuf, Value>);
impl Errors {
    fn read(&mut self, path: &Path) -> Value {
        if let Some(doc) = self.1.get(path) {
            return doc.clone();
        }
        let doc = self.load(path);
        self.1.insert(path.to_owned(), doc.clone());
        doc
    }
    fn load(&mut self, path: &Path) -> Value {
        match fs::read_to_string(path) {
            Ok(text) => match config_text::read(path, &text) {
                Ok(v) if v.is_object() || v.is_array() => return v,
                _ => self.0.push(format!("{}: invalid configuration", path.display())),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => self.0.push(format!("{}: {e}", path.display())),
        }
        Value::Null
    }
    fn entries(&mut self, file: &Path, hooks: &Value) -> Vec<Entry> {
        let mut out = Vec::new();
        let mut invalid = || self.0.push(format!("{}: invalid hook entry", file.display()));
        let Some(events) = hooks.as_object() else {
            if !hooks.is_null() {
                invalid();
            }
            return out;
        };
        for (event, groups) in events {
            if matches!(event.as_str(), "state" | "modules") {
                continue;
            }
            let Some(groups) = groups.as_array() else {
                continue;
            };
            for (group, g) in groups.iter().enumerate() {
                let Some(handlers) = g["hooks"].as_array() else {
                    invalid();
                    continue;
                };
                for (index, raw) in handlers.iter().enumerate() {
                    if !raw.is_object() {
                        invalid();
                        continue;
                    }
                    let data = json!({
                        "event":event,"matcher":g["matcher"],
                        "type":raw.get("type").cloned().unwrap_or(json!("command")),
                        "command":raw["command"],"timeout":raw["timeout"],
                        "onFailure":raw["onFailure"],"raw":raw
                    });
                    out.push(Entry { data, group, index });
                }
            }
        }
        out
    }
}

struct Page<'a> {
    home: &'a Path,
    stack: Option<&'a Path>,
    connected: Vec<String>,
    settings: Value,
    config: Value,
    grok: Value,
    local: Value,
    items: BTreeMap<String, Value>,
    errors: Errors,
}

impl<'a> Page<'a> {
    fn new(home: &'a Path, stack: Option<&'a Path>, connected: Vec<String>, errors: Errors) -> Page<'a> {
        let (settings, config) = (Value::Null, Value::Null);
        Page {
            home,
            stack,
            connected,
            settings,
            config,
            grok: Value::Null,
            local: Value::Null,
            items: BTreeMap::new(),
            errors,
        }
    }

    fn files(&mut self, agent: &str, file: &Path, hooks: &Value, source: &str, project: Option<&Path>) {
        for entry in self.errors.entries(file, hooks) {
            let mut key = entry.key(source, project);
            if source == "outside" {
                let block = entry.key("stack", None);
                if self.items.get(&block).is_some_and(|item| !item["agents"][agent].is_null()) {
                    key = block;
                }
            }
            let item = self.items.entry(key.clone()).or_insert_with(|| {
                let mut item = entry_item(&key, &entry, source, file, project);
                if source == "stack" {
                    item["kind"] = json!("block");
                }
                item
            });
            let mut location = json!({"agent":agent,"file":file,"source":source,"group":entry.group,"index":entry.index,"data":entry.data});
            if source == "outside" && agent == "codex" {
                location["key"] = json!(trust::identity(&file.to_string_lossy(), &entry).0);
            }
            if source != "stack" {
                location["shared"] =
                    json!(hooks[entry.event()][entry.group]["hooks"].as_array().is_some_and(|a| a.len() > 1));
            }
            item["_sources"].as_array_mut().unwrap().push(location);
            let state = if source == "stack" {
                "not set"
            } else if agent == "codex" {
                trust::state(&self.config, &file.to_string_lossy(), &entry, None)
            } else {
                "runs"
            };
            checks::record(item, agent, &entry, state);
            checks::script(item, &entry, self.home, self.stack, project, None);
        }
    }

    fn scan(&mut self, projects: &[PathBuf]) {
        if let Some(root) = self.stack {
            let path = root.join("agents/stack.toml");
            let blocks = self.errors.read(&path);
            for agent in ["claude", "codex"] {
                self.files(agent, &path, &blocks[agent]["hooks"], "stack", None);
            }
        }
        let settings = Claude.settings(self.home);
        let config = Codex.settings(self.home);
        self.settings = self.errors.read(&settings);
        self.config = self.errors.read(&config);
        self.disabled(self.home, None);
        self.native_files(self.home, None);
        self.files("claude", &settings, &self.settings["hooks"].clone(), "outside", None);
        self.files("codex", &config, &self.config["hooks"].clone(), "outside", None);
        let file = config.with_file_name("hooks.json");
        let hooks = self.errors.read(&file);
        self.files("codex", &file, hooks.get("hooks").unwrap_or(&hooks), "outside", None);
        for dir in projects {
            self.disabled(dir, Some(dir));
            self.native_files(dir, Some(dir));
            for (agent, file) in write::locations(dir) {
                let doc = self.errors.read(&file);
                let hooks = if agent == "codex" { doc.get("hooks").unwrap_or(&doc) } else { &doc["hooks"] };
                self.files(agent, &file, hooks, "project", Some(dir));
            }
        }
        self.plugins();
        self.match_installed();
        self.compatibility();
    }

    fn finish(mut self) -> Value {
        self.facts();
        let disabled = self.settings["disableAllHooks"] == true;
        let agents: Vec<_> = self
            .connected
            .iter()
            .map(|id| {
                let supported = save::AGENTS.contains(&agents::canonical(id));
                let file = agents::get(id).map(|f| find_stack::short(&self.home.join(f.home)));
                json!({"id":id,"name":connected_agents::name_of(id),"supported":supported,"file":file,"store":agents::canonical(id)})
            })
            .collect();
        let mut hooks = Vec::new();
        for mut item in std::mem::take(&mut self.items).into_values() {
            item.as_object_mut().unwrap().remove("_sources");
            for key in ["_roots", "_managed", "_stackEntries"] {
                item.as_object_mut().unwrap().remove(key);
            }
            checks::finish(&mut item, &self.connected, disabled);
            hooks.push(item);
        }
        self.relations(&mut hooks);
        json!({"agents":agents,"hooks":hooks,"errors":self.errors.0})
    }
}

fn new_item(key: &str, name: &str, source: &str, file: &Path) -> Value {
    json!({"id":sha256(key.as_bytes()),"name":name,"source":source,"file":file,"where":find_stack::short(file),"agents":{},"entries":[],"problems":[],"scripts":[],"_sources":[]})
}

fn entry_item(key: &str, entry: &Entry, source: &str, file: &Path, project: Option<&Path>) -> Value {
    let mut item = new_item(key, &entry.name(), source, file);
    if let Some(dir) = project {
        item["project"] = json!(dir);
    }
    item["entries"] = json!([entry.data]);
    item
}

fn project_dirs(state: &Path) -> Result<Vec<PathBuf>, String> {
    let Some(db) = database::open_to_read(state)? else {
        return Ok(vec![]);
    };
    Ok(project_modes::all(&db)?.into_iter().filter(|p| p.has_mode()).map(|p| p.dir).collect())
}

pub fn hooks_json() -> Result<String, String> {
    let home = find_stack::home().ok_or("cannot find home")?;
    let mut errors = Errors::default();
    let stack = find_stack::stack().map_err(|e| errors.0.push(e)).ok();
    let state = whystack_folders::state_dir()?;
    let connected = connected_agents::State::from_json(&errors.read(&state.join(connected_agents::FILE))).connected;
    let projects = project_dirs(&state).unwrap_or_else(|e| {
        errors.0.push(e);
        vec![]
    });
    let mut page = Page::new(&home, stack.as_deref(), connected, errors);
    page.scan(&projects);
    Ok(page.finish().to_string())
}
