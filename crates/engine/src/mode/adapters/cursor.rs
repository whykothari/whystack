use super::mcp_file::{McpFile, command_of, url_of};
use crate::mode::adapters::{self, ModeJob, ModeAdapter, OwnedFile, ValueAsk};
use crate::mode::Ctx;
use crate::pretty;
use whystack_providers::agents::adapters::cursor::cursor_data;
use crate::mode::project_modes::ProjectMode;
use whystack_stack::find_stack::short;
use whystack_stack::stack_files::strings;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

pub struct Cursor;

pub fn cursor_file(home: &Path, dir: &Path) -> PathBuf {
    cursor_data(home).join(format!(
        "projects/{}/mcp-disabled.json",
        crate::mode::mode_diff::cursor_slug(&dir.display().to_string())
    ))
}

const SERVERS: McpFile = McpFile { agent: "Cursor", rel: ".cursor/mcp.json", config: ".cursor", shape };

fn shape(def: &Value) -> Option<Value> {
    match url_of(def) {
        Some(url) => Some(json!({ "url": url })),
        None => command_of(def).map(Value::Object),
    }
}

fn leave_off(ctx: &mut Ctx, dir: &Path, off: &[String]) -> Vec<String> {
    if off.is_empty() || !cursor_data(&ctx.env.home).is_dir() {
        return Vec::new();
    }
    let file = cursor_file(&ctx.env.home, dir);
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
    let add = adapters::minus(off, &have);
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
    ctx.say(format!("The Cursor CLI leaves these MCP servers off in {}: {}", short(dir), adapters::names(&add)));
    add
}

impl ModeAdapter for Cursor {
    fn id(&self) -> &'static str {
        "cursor"
    }

    fn settings(&self) -> Option<OwnedFile> {
        Some(SERVERS.owned_file())
    }

    fn values(&self, ctx: &Ctx, ask: &ValueAsk) -> Value {
        SERVERS.values(ctx, &ask.pick["mcp"])
    }

    fn ready(&self, ctx: &mut Ctx, dir: &Path, owned: &ProjectMode) -> Result<(), String> {
        let file = cursor_file(&ctx.env.home, dir);
        if !owned.list("cursor", "off").is_empty() && ctx.view.exists(&file) && !matches!(ctx.read_json(&file), Ok(Some(Value::Array(_)))) {
            return Err(format!(
                "{} is not a JSON list, so whystack cannot undo the mode. Fix the file, then run again",
                short(&file)
            ));
        }
        Ok(())
    }

    fn apply(&self, ctx: &mut Ctx, job: &ModeJob, row: &mut ProjectMode) -> Result<(), String> {
        row.set("cursor", "off", leave_off(ctx, job.dir, job.mcp_off));
        row.set("cursor", "old", SERVERS.apply(ctx, job, &job.values["cursor"])?);
        Ok(())
    }

    fn unuse(&self, ctx: &mut Ctx, dir: &Path, owned: &ProjectMode, _keep: Option<&Value>) -> Result<Vec<String>, String> {
        turn_on(ctx, dir, owned)?;
        Ok(Vec::new())
    }

    fn forget(&self, ctx: &mut Ctx, row: &ProjectMode) -> Result<(), String> {
        turn_on(ctx, &row.dir, row)
    }
}

fn turn_on(ctx: &mut Ctx, dir: &Path, owned: &ProjectMode) -> Result<(), String> {
    let file = cursor_file(&ctx.env.home, dir);
    if owned.list("cursor", "off").is_empty() {
        return Ok(());
    }
    if let Some(value) = ctx.read_json(&file)? {
        if !value.is_array() {
            return Err(format!("{} is not a JSON list, so whystack kept it. Fix the file, then run again", short(&file)));
        }
        let rest = adapters::without(&value, &owned.list("cursor", "off"));
        if rest.is_empty() {
            ctx.view.remove(&file)?;
            adapters::prune_dirs(ctx, &file, 1);
        } else {
            ctx.write_json(&file, &json!(rest))?;
        }
    }
    Ok(())
}
