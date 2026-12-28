pub mod claude;
pub mod codex;
mod config_edits;
pub mod files;

use super::*;
use serde_json::Map;
use whystack_providers::mcp_servers::sync::*;

pub struct Toggle<'a> {
    pub home: &'a Path,
    pub name: &'a str,
    pub all: Map<String, Value>,
    pub mine: Option<&'a Server>,
}

pub trait ServerAdapter: Sync {
    fn id(&self) -> &'static str;

    fn project(&self, home: &Path, dir: &Path, name: &str, on: bool) -> Result<(), String>;

    fn toggle(&self, job: Toggle, on: bool) -> Result<(), String>;
}

static ALL: [&dyn ServerAdapter; 9] = [
    &claude::Claude,
    &codex::Codex,
    &files::Files("antigravity"),
    &files::Files("copilot"),
    &files::Files("cursor"),
    &files::Files("grok"),
    &files::Files("opencode"),
    &files::Files("pi"),
    &files::Files("vscode"),
];

fn keep_copy(agent: &str, name: &str, server: &Server, mut all: Map<String, Value>) -> Result<(), String> {
    let before = all.get(agent).and_then(|m| m.get(name)).cloned();
    let copy = Value::Object(redact(agent, name, server.clone(), before.as_ref()));
    all.entry(agent)
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or("the saved copies are not valid")?
        .insert(name.to_string(), copy.clone());
    let saved = save_catalog(&all);
    if let Some(why) = off_blocker(agent, name, server, saved.then_some(&copy)) {
        return Err(format!("The page does not turn {name} off: {}.", why.trim_end_matches('.')));
    }
    if !keychain_holds(agent, name, server) {
        return Err(format!(
            "The page does not turn {name} off: the Keychain does not hold its secrets now, so the page could not turn it on again."
        ));
    }
    Ok(())
}

pub fn find(id: &str) -> Option<&'static dyn ServerAdapter> {
    ALL.iter().copied().find(|a| a.id() == id)
}
