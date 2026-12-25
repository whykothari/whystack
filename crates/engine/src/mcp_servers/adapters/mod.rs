pub mod claude;
pub mod codex;

use super::*;
use serde_json::Map;
use whystack_providers::mcp_servers::sync::Server;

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

static ALL: [&dyn ServerAdapter; 2] = [&claude::Claude, &codex::Codex];

pub fn find(id: &str) -> Option<&'static dyn ServerAdapter> {
    ALL.iter().copied().find(|a| a.id() == id)
}
