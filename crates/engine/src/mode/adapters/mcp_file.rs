use crate::mode::Ctx;
use crate::mode::adapters::{self, ModeJob, OwnedFile};
use whystack_stack::find_stack::short;
use serde_json::{Map, Value, json};
use std::path::Path;

pub struct McpFile {
    pub agent: &'static str,
    pub rel: &'static str,
    pub config: &'static str,
    pub shape: fn(&Value) -> Option<Value>,
}

pub fn has_secret(def: &Value) -> bool {
    ["env", "headers"].iter().any(|k| def[k].as_object().is_some_and(|m| !m.is_empty()))
}

pub fn url_of(def: &Value) -> Option<&str> {
    def["url"].as_str().filter(|u| !u.is_empty())
}

pub fn command_of(def: &Value) -> Option<Map<String, Value>> {
    let command = def["command"].as_str().filter(|c| !c.is_empty())?;
    let mut out = Map::new();
    out.insert("command".into(), json!(command));
    if let Some(args) = def["args"].as_array().filter(|a| !a.is_empty()) {
        out.insert("args".into(), json!(args));
    }
    Some(out)
}

fn is_link(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|m| m.file_type().is_symlink())
}

impl McpFile {
    pub fn owned_file(&self) -> OwnedFile {
        OwnedFile { rel: self.rel, remove_empty: true, prune: 1 }
    }

    pub fn in_use(&self, ctx: &Ctx) -> bool {
        ctx.env.home.join(self.config).is_dir()
    }

    pub fn values(&self, ctx: &Ctx, mcp: &Value) -> Value {
        if !self.in_use(ctx) {
            return json!({});
        }
        let servers: Map<String, Value> = mcp
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(_, def)| !has_secret(def))
            .filter_map(|(name, def)| Some((name.clone(), (self.shape)(def)?)))
            .collect();
        if servers.is_empty() { json!({}) } else { json!({ "mcpServers": servers }) }
    }

    pub fn apply(&self, ctx: &mut Ctx, job: &ModeJob, keys: &Value) -> Result<Option<Value>, String> {
        if !self.in_use(ctx) {
            return Ok(None);
        }
        let file = job.dir.join(self.rel);
        let shown = short(&file);
        let wanted = keys["mcpServers"].as_object().cloned().unwrap_or_default();
        let all: Vec<String> = job.mcp.as_object().into_iter().flatten().map(|(k, _)| k.clone()).collect();
        let left_out: Vec<String> = all.into_iter().filter(|n| !wanted.contains_key(n)).collect();
        if !left_out.is_empty() {
            ctx.say(format!(
                "{} does not get these MCP servers in {shown}: {}. Each has an env or a header value, or a type that {} cannot read",
                self.agent,
                adapters::names(&left_out),
                self.agent
            ));
        }
        if wanted.is_empty() {
            return Ok(None);
        }
        if is_link(&file) || file.parent().is_some_and(is_link) {
            ctx.say(format!("warning: {shown} is behind a link, so {} gets no MCP servers of the mode", self.agent));
            return Ok(None);
        }
        let Ok(have) = ctx.read_json(&file) else {
            ctx.say(format!("warning: {shown} is not valid JSON, so {} gets no MCP servers of the mode", self.agent));
            return Ok(None);
        };
        let have = have.unwrap_or(json!({}));
        let new: Map<String, Value> = wanted.into_iter().filter(|(name, _)| have["mcpServers"].get(name).is_none()).collect();
        if new.is_empty() {
            return Ok(None);
        }
        let added: Vec<String> = new.keys().cloned().collect();
        let old = adapters::write_keys(ctx, &file, &json!({ "mcpServers": new }), None)?;
        ctx.say(format!("{} gets these MCP servers in {shown}: {}", self.agent, adapters::names(&added)));
        Ok(Some(old))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_with_a_secret_stays_out() {
        assert!(has_secret(&json!({ "command": "x", "env": { "K": "v" } })));
        assert!(has_secret(&json!({ "url": "https://x", "headers": { "Authorization": "Bearer t" } })));
        assert!(!has_secret(&json!({ "command": "x", "env": {} })));
        assert!(!has_secret(&json!({ "type": "http", "url": "https://x/mcp" })));
    }

    #[test]
    fn reads_a_command_and_a_url() {
        let def = json!({ "type": "stdio", "command": "npx", "args": ["-y", "pkg"] });
        assert_eq!(Value::Object(command_of(&def).unwrap()), json!({ "command": "npx", "args": ["-y", "pkg"] }));
        assert_eq!(url_of(&json!({ "type": "http", "url": "https://x/mcp" })), Some("https://x/mcp"));
        assert!(command_of(&json!({ "url": "https://x" })).is_none());
    }
}
