use crate::device::adapters::hooks::import::{Edits, without_tables};
use crate::new_stack::from_mac::secrets::secret_server;
use serde_json::{Map, Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use whystack_base::{config_text, toml_text};
use whystack_providers::agents::adapters::{claude::claude_json, codex::codex_config};
use whystack_providers::mcp_servers::adapters::{OFF_COMMAND, config_path, document, settings};
use whystack_providers::mcp_servers::sync::{app_managed, non_empty};
use whystack_stack::mcp_servers::server_ok;

pub struct Found {
    pub name: String,
    pub file: PathBuf,
    pub moves: bool,
    raw: Value,
}

const EXTRA: &str = "It uses settings that a plugin cannot keep.";
const ALLOWED: [&str; 9] = ["type", "command", "args", "env", "url", "headers", "enabled", "native", "nativeAgent"];
const OTHERS: [&str; 7] = ["cursor", "vscode", "copilot", "antigravity", "grok", "opencode", "pi"];

impl Found {
    pub fn on(&self) -> bool {
        self.moves && self.raw["enabled"] != false
    }

    pub fn has_address(&self) -> bool {
        (self.raw["command"].is_string() && self.raw["command"] != OFF_COMMAND) || self.raw["url"].is_string()
    }

    pub fn shape(&self) -> Result<Value, String> {
        let raw = &self.raw;
        let map = raw.as_object().ok_or("Its settings cannot be read.")?;
        if app_managed(map) {
            return Err("Its app manages it.".into());
        }
        if map.iter().any(|(k, v)| non_empty(v) && !ALLOWED.contains(&k.as_str())) || raw["type"] == "sse" {
            return Err(EXTRA.into());
        }
        let command = raw["command"].as_str();
        if command.is_some_and(|c| c.contains('/')) {
            return Err("Its command is a full path, and a plugin needs a command name.".into());
        }
        let (kind, keys) = match command {
            Some(_) => ("stdio", &["command", "args", "env"][..]),
            None => ("streamable-http", &["url", "headers"][..]),
        };
        let mut out = Map::from_iter([("type".to_string(), json!(kind))]);
        for key in keys.iter().filter(|k| non_empty(&raw[**k])) {
            out.insert(key.to_string(), raw[*key].clone());
        }
        let out = Value::Object(out);
        if server_ok("server", &out) { Ok(out) } else { Err(EXTRA.into()) }
    }

    pub fn plugin(&self) -> Result<Value, String> {
        let shape = self.shape()?;
        if secret_server(&shape) { Err("It holds a secret, or a value that looks like one.".into()) } else { Ok(shape) }
    }

    pub fn take_out(&self, edits: &mut Edits) -> Result<(), String> {
        let toml = config_text::is_toml(&self.file);
        let key = if toml { "mcp_servers" } else { "mcpServers" };
        if !edits.contains_key(&self.file) {
            let text =
                fs::read_to_string(&self.file).map_err(|e| format!("cannot read {}: {e}", self.file.display()))?;
            edits.insert(self.file.clone(), (Some(text.clone()), text));
        }
        let Some((_, text)) = edits.get_mut(&self.file) else { return Ok(()) };
        let mut doc = config_text::read(&self.file, text)?;
        if let Some(servers) = doc[key].as_object_mut() {
            servers.shift_remove(&self.name);
        }
        if toml && doc[key] == json!({}) {
            doc.as_object_mut().map(|m| m.shift_remove(key));
        }
        let names = [self.name.clone(), toml_text::quote(&self.name)];
        let cut = |name: &String| without_tables(text, &format!("{key}.{name}")).0;
        let kept = names.iter().filter(|_| toml).map(cut).find(|t| toml_text::parse(t).as_ref() == Ok(&doc));
        *text = kept.unwrap_or_else(|| config_text::render(&self.file, &doc));
        Ok(())
    }
}

fn in_document(file: PathBuf, key: &str, moves: bool) -> Vec<Found> {
    let doc = document(&file).map(|(_, v)| v).unwrap_or_default();
    let one = |(name, raw): (&String, &Value)| {
        let mut raw = raw.clone();
        if let Some(headers) = raw.as_object_mut().and_then(|m| m.shift_remove("http_headers")) {
            raw["headers"] = headers;
        }
        Found { name: name.clone(), file: file.clone(), moves, raw }
    };
    doc[key].as_object().into_iter().flatten().map(one).collect()
}

fn in_settings(agent: &str, root: &Path, project: bool) -> Vec<Found> {
    let agent = OTHERS.into_iter().find(|a| *a == agent);
    let Some((agent, file)) = agent.and_then(|a| Some((a, config_path(a, root, project).ok()?))) else {
        return Vec::new();
    };
    let one = |(name, raw)| Found { name, file: file.clone(), moves: false, raw };
    settings(agent, root, project).unwrap_or_default().into_iter().map(one).collect()
}

pub fn found(agent: &str, home: &Path) -> Vec<Found> {
    match agent {
        "claude" => in_document(claude_json(home), "mcpServers", true),
        "codex" => in_document(codex_config(home), "mcp_servers", true),
        _ => in_settings(agent, home, false),
    }
}

pub fn in_project(dir: &Path) -> Vec<Found> {
    let mut out = in_document(dir.join(".mcp.json"), "mcpServers", false);
    out.extend(in_document(codex_config(dir), "mcp_servers", false));
    for agent in OTHERS.into_iter().filter(|a| *a != "copilot") {
        out.extend(in_settings(agent, dir, true));
    }
    out
}
