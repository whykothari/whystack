use super::mcp_file::{McpFile, command_of, url_of};
use super::table::{Agent, Install};
use crate::engine::Ctx;
use crate::engine::port::{self, ModeJob, ModeWriter, OwnedFile, ValueAsk};
use crate::jsonpath;
use crate::projects::owned::Owned;
use crate::providers::port::AgentActs;
use crate::setup::short;
use crate::stack::rules::strings;
use serde_json::{Value, json};
use std::path::Path;

pub const AGENT: Agent = Agent {
    id: "copilot",
    company: "Microsoft",
    name: "GitHub Copilot CLI",
    bins: &["copilot"],
    apps: &[],
    config: ".copilot",
    mcp: false,
    acp: "github-copilot-cli",
    install: Install::Npm("@github/copilot"),
    site: "https://github.com/features/copilot/cli",
    login: &[],
    logout: &[],
};

pub struct Copilot;

impl AgentActs for Copilot {}

pub const SETTINGS: &str = crate::modediff::COPILOT;

const SERVERS: McpFile = McpFile { agent: "Copilot CLI", rel: ".github/mcp.json", config: ".copilot", shape };

fn shape(def: &Value) -> Option<Value> {
    let mut out = match url_of(def) {
        Some(url) => {
            let kind = if def["type"] == "sse" { "sse" } else { "http" };
            json!({ "type": kind, "url": url })
        }
        None => {
            let mut map = command_of(def)?;
            map.insert("type".into(), json!("local"));
            Value::Object(map)
        }
    };
    out["tools"] = json!(["*"]);
    Some(out)
}

fn leave_off(ctx: &mut Ctx, dir: &Path, off: &[String]) -> Vec<String> {
    if off.is_empty() {
        return Vec::new();
    }
    let file = dir.join(SETTINGS);
    let Ok(value) = ctx.read_json(&file) else {
        ctx.say(format!(
            "warning: {} is not valid JSON, so Copilot CLI does not leave the servers off",
            short(&file)
        ));
        return Vec::new();
    };
    let have = value.as_ref().map(|v| strings(&v["disabledMcpServers"])).unwrap_or_default();
    let add = port::minus(off, &have);
    if add.is_empty() {
        return Vec::new();
    }
    let mut value = value.unwrap_or(json!({}));
    let mut all = have;
    all.extend(add.iter().cloned());
    value["disabledMcpServers"] = json!(all);
    if ctx.write_json(&file, &value).is_err() {
        ctx.say(format!("warning: whystack could not write {}", short(&file)));
        return Vec::new();
    }
    ctx.say(format!("Copilot CLI leaves these MCP servers off in {}: {}", short(dir), port::names(&add)));
    add
}

impl ModeWriter for Copilot {
    fn id(&self) -> &'static str {
        "copilot"
    }

    fn settings(&self) -> Option<OwnedFile> {
        Some(SERVERS.owned_file())
    }

    fn old<'a>(&self, row: &'a Owned) -> Option<&'a Value> {
        row.copilot_old.as_ref()
    }

    fn values(&self, ctx: &Ctx, ask: &ValueAsk) -> Value {
        SERVERS.values(ctx, &ask.pick["mcp"])
    }

    fn ready(&self, ctx: &mut Ctx, dir: &Path, owned: &Owned) -> Result<(), String> {
        if !owned.copilot_off.is_empty() && !port::valid(ctx, &dir.join(SETTINGS)) {
            return Err(format!(
                "{}/{SETTINGS} is not valid JSON, so whystack cannot undo the mode. Fix the file, then run again",
                short(dir)
            ));
        }
        Ok(())
    }

    fn apply(&self, ctx: &mut Ctx, job: &ModeJob, row: &mut Owned) -> Result<(), String> {
        row.copilot_off = leave_off(ctx, job.dir, job.mcp_off);
        row.copilot_old = SERVERS.apply(ctx, job, &job.values["copilot"])?;
        Ok(())
    }

    fn unuse(&self, ctx: &mut Ctx, dir: &Path, owned: &Owned, _keep: Option<&Value>) -> Result<Vec<String>, String> {
        let file = dir.join(SETTINGS);
        if owned.copilot_off.is_empty() {
            return Ok(Vec::new());
        }
        let Some(mut value) = ctx.read_json(&file)? else {
            return Ok(Vec::new());
        };
        if let Some(list) = value.get("disabledMcpServers").filter(|v| !v.is_null()) {
            let rest = port::without(list, &owned.copilot_off);
            if rest.is_empty() {
                jsonpath::del(&mut value, &["disabledMcpServers".into()]);
            } else {
                value["disabledMcpServers"] = json!(rest);
            }
        }
        if value == json!({}) {
            ctx.view.remove(&file)?;
            port::prune_dirs(ctx, &file, 2);
        } else {
            ctx.write_json(&file, &value)?;
        }
        Ok(Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_the_copilot_shape() {
        assert_eq!(
            shape(&json!({ "type": "stdio", "command": "npx", "args": ["pkg"] })),
            Some(json!({ "command": "npx", "args": ["pkg"], "type": "local", "tools": ["*"] }))
        );
        assert_eq!(
            shape(&json!({ "type": "http", "url": "https://x/mcp" })),
            Some(json!({ "type": "http", "url": "https://x/mcp", "tools": ["*"] }))
        );
        assert_eq!(shape(&json!({})), None);
    }
}
