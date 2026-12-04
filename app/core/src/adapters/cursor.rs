use super::mcp_file::{McpFile, command_of, url_of};
use super::table::{Agent, Install};
use crate::engine::port::{self, ModeJob, ModeWriter, OwnedFile, ValueAsk};
use crate::engine::{Ctx, pretty};
use crate::projects::owned::Owned;
use crate::providers::port::AgentActs;
use crate::setup::short;
use crate::stack::rules::strings;
use serde_json::{Value, json};
use std::path::Path;

pub const AGENT: Agent = Agent {
    id: "cursor",
    company: "xAI",
    name: "Cursor",
    bins: &["cursor-agent", "cursor"],
    apps: &["Cursor.app"],
    config: ".cursor",
    mcp: false,
    acp: "cursor",
    install: Install::Script("https://cursor.com/install"),
    site: "https://cursor.com/cli",
    login: &[],
    logout: &[],
};

pub struct Cursor;

impl AgentActs for Cursor {}

const SERVERS: McpFile = McpFile { agent: "Cursor", rel: ".cursor/mcp.json", config: ".cursor", shape };

fn shape(def: &Value) -> Option<Value> {
    match url_of(def) {
        Some(url) => Some(json!({ "url": url })),
        None => command_of(def).map(Value::Object),
    }
}

fn leave_off(ctx: &mut Ctx, dir: &Path, off: &[String]) -> Vec<String> {
    if off.is_empty() || !ctx.env.cursor_base().is_dir() {
        return Vec::new();
    }
    let file = ctx.env.cursor_file(dir);
    let value = match ctx.read_json(&file) {
        Ok(Some(v)) if v.is_array() => Some(v),
        Ok(None) => None,
        _ => {
            ctx.say(format!(
                "warning: {} is not a JSON list, so the Cursor CLI does not leave the servers off",
                short(&file)
            ));
            return Vec::new();
        }
    };
    let have = value.as_ref().map(strings).unwrap_or_default();
    let add = port::minus(off, &have);
    if add.is_empty() {
        return Vec::new();
    }
    let mut all = have;
    all.extend(add.iter().cloned());
    let mode = if value.is_some() { 0o600 } else { 0o644 };
    if ctx.view.write_mode(&file, &pretty(&json!(all)), mode).is_err() {
        ctx.say(format!("warning: whystack could not write {}", short(&file)));
        return Vec::new();
    }
    ctx.say(format!("The Cursor CLI leaves these MCP servers off in {}: {}", short(dir), port::names(&add)));
    add
}

impl ModeWriter for Cursor {
    fn id(&self) -> &'static str {
        "cursor"
    }

    fn settings(&self) -> Option<OwnedFile> {
        Some(SERVERS.owned_file())
    }

    fn old<'a>(&self, row: &'a Owned) -> Option<&'a Value> {
        row.cursor_old.as_ref()
    }

    fn values(&self, ctx: &Ctx, ask: &ValueAsk) -> Value {
        SERVERS.values(ctx, &ask.pick["mcp"])
    }

    fn ready(&self, ctx: &mut Ctx, dir: &Path, owned: &Owned) -> Result<(), String> {
        let file = ctx.env.cursor_file(dir);
        if !owned.cursor_off.is_empty() && ctx.view.exists(&file) && !matches!(ctx.read_json(&file), Ok(Some(Value::Array(_)))) {
            return Err(format!(
                "{} is not a JSON list, so whystack cannot undo the mode. Fix the file, then run again",
                short(&file)
            ));
        }
        Ok(())
    }

    fn apply(&self, ctx: &mut Ctx, job: &ModeJob, row: &mut Owned) -> Result<(), String> {
        row.cursor_off = leave_off(ctx, job.dir, job.mcp_off);
        row.cursor_old = SERVERS.apply(ctx, job, &job.values["cursor"])?;
        Ok(())
    }

    fn unuse(&self, ctx: &mut Ctx, dir: &Path, owned: &Owned, _keep: Option<&Value>) -> Result<Vec<String>, String> {
        let file = ctx.env.cursor_file(dir);
        if !owned.cursor_off.is_empty()
            && let Some(value) = ctx.read_json(&file)?
        {
            let rest = port::without(&value, &owned.cursor_off);
            if rest.is_empty() {
                ctx.view.remove(&file)?;
                port::prune_dirs(ctx, &file, 1);
            } else {
                ctx.write_json(&file, &json!(rest))?;
            }
        }
        Ok(Vec::new())
    }
}
