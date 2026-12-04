use super::mcp_file::{McpFile, command_of, url_of};
use super::table::{Agent, Install};
use crate::engine::Ctx;
use crate::engine::port::{ModeJob, ModeWriter, OwnedFile, ValueAsk};
use crate::projects::owned::Owned;
use crate::providers::port::AgentActs;
use serde_json::{Value, json};

pub const AGENT: Agent = Agent {
    id: "antigravity",
    company: "Google",
    name: "Antigravity",
    bins: &["agy", "antigravity"],
    apps: &["Antigravity.app"],
    config: ".gemini/antigravity",
    mcp: false,
    acp: "antigravity-acp",
    install: Install::None,
    site: "https://antigravity.google",
    login: &[],
    logout: &[],
};

pub struct Antigravity;

impl AgentActs for Antigravity {}

const SERVERS: McpFile = McpFile { agent: "Antigravity", rel: ".agents/mcp_config.json", config: ".gemini/antigravity", shape };

fn shape(def: &Value) -> Option<Value> {
    if def["type"] == "sse" {
        return None;
    }
    match url_of(def) {
        Some(url) => Some(json!({ "serverUrl": url })),
        None => command_of(def).map(Value::Object),
    }
}

impl ModeWriter for Antigravity {
    fn id(&self) -> &'static str {
        "antigravity"
    }

    fn settings(&self) -> Option<OwnedFile> {
        Some(SERVERS.owned_file())
    }

    fn old<'a>(&self, row: &'a Owned) -> Option<&'a Value> {
        row.antigravity_old.as_ref()
    }

    fn values(&self, ctx: &Ctx, ask: &ValueAsk) -> Value {
        SERVERS.values(ctx, &ask.pick["mcp"])
    }

    fn apply(&self, ctx: &mut Ctx, job: &ModeJob, row: &mut Owned) -> Result<(), String> {
        row.antigravity_old = SERVERS.apply(ctx, job, &job.values["antigravity"])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_the_antigravity_shape() {
        assert_eq!(shape(&json!({ "type": "http", "url": "https://x/mcp" })), Some(json!({ "serverUrl": "https://x/mcp" })));
        assert_eq!(shape(&json!({ "type": "sse", "url": "https://x/sse" })), None);
        assert_eq!(shape(&json!({ "command": "npx" })), Some(json!({ "command": "npx" })));
    }
}
