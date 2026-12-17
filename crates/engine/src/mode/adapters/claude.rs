use crate::Act;
use crate::mode::Ctx;
use crate::mode::adapters::{self, ModeAdapter, ModeJob, OwnedFile};
use crate::mode::project_modes::ProjectMode;
use serde_json::{Value, json};
use std::path::Path;
use whystack_base::json_paths;
use whystack_base::run_program;
use whystack_base::run_program::Spec;
use whystack_providers::agents::adapters::claude::claude_json;
use whystack_stack::find_stack::short;
use whystack_stack::stack_files::strings;

pub struct Claude;

pub fn claude_cli(ctx: &mut Ctx, dir: Option<&Path>, args: &[&str], stdin: Option<&str>) -> bool {
    let file = claude_json(&ctx.env.home);
    let Ok(copy) = ctx.view.at(&file) else {
        return false;
    };
    let config = copy.parent().map(Path::to_path_buf).unwrap_or_default();
    let mut spec = Spec::new("claude");
    spec.args(args).env("CLAUDE_CONFIG_DIR", &config);
    if let Some(dir) = dir {
        spec.current_dir(dir);
    }
    if let Some(text) = stdin {
        spec.input(text);
    }
    let ok = run_program::run(&spec).is_ok_and(|o| o.ok);
    if ok {
        ctx.acts.push(Act::Run {
            program: "claude".into(),
            args: args.iter().map(|a| a.to_string()).collect(),
            dir: dir.map(Path::to_path_buf),
            stdin: stdin.map(str::to_string),
        });
    }
    ok
}

const SETTINGS: &str = ".claude/settings.local.json";

fn off_path(dir: &str) -> Vec<String> {
    vec!["projects".into(), dir.into(), "disabledMcpServers".into()]
}

fn server<'a>(value: &'a Option<Value>, dir: &str, name: &str) -> Option<&'a Value> {
    value.as_ref().and_then(|v| v["projects"][dir]["mcpServers"].get(name).filter(|s| !s.is_null()))
}

pub fn plain_url(def: &Value) -> bool {
    let Some(map) = def.as_object() else {
        return false;
    };
    if map.keys().any(|k| !["type", "command", "url"].contains(&k.as_str())) {
        return false;
    }
    let url = def["url"].as_str().unwrap_or("");
    if url.contains(['?', '@', '#']) {
        return false;
    }
    let rest = match url.find("://") {
        Some(i)
            if url[..i].chars().next().is_some_and(|c| c.is_ascii_alphabetic())
                && url[..i].chars().all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c)) =>
        {
            &url[i + 3..]
        }
        _ => url,
    };
    let path = rest.find('/').map_or("", |i| &rest[i..]);
    let path = path.trim_end_matches('/');
    ["", "/mcp", "/sse", "/mcp/sse", "/v1/mcp", "/v1/sse", "/mcp/v1"].contains(&path)
}

fn add(ctx: &mut Ctx, dir: &Path, name: &str, def: &Value) -> bool {
    let text = def.to_string();
    if claude_cli(ctx, Some(dir), &["mcp", "add-json", "--scope", "local", name, "-"], Some(&text)) {
        return true;
    }
    if plain_url(def) && claude_cli(ctx, Some(dir), &["mcp", "add-json", "--scope", "local", name, text.as_str()], None)
    {
        return true;
    }
    ctx.say(format!(
        "Claude did not read the MCP server {name} on stdin. It can hold a secret, so run whystack mode from a terminal to add it"
    ));
    false
}

fn remove(ctx: &mut Ctx, dir: &Path, name: &str) -> bool {
    claude_cli(ctx, Some(dir), &["mcp", "remove", "--scope", "local", name], None)
}

fn add_servers(ctx: &mut Ctx, job: &ModeJob, row: &mut ProjectMode) {
    let d = job.dir.display().to_string();
    for (name, def) in job.mcp.as_object().cloned().unwrap_or_default() {
        let file = claude_json(&ctx.env.home);
        let now = ctx.read_json(&file).ok().flatten();
        if job.kept.contains(&name) {
            row.push("claude", "mcp", name);
        } else if server(&now, &d, &name).is_some() {
            ctx.say(format!(
                "Claude has an MCP server {name} in {} already, so whystack keeps it and adds none",
                short(job.dir)
            ));
        } else if add(ctx, job.dir, &name, &def) {
            row.push("claude", "mcp", name);
        } else {
            ctx.say(format!("warning: Claude did not add the MCP server {name}"));
        }
    }
}

fn leave_off(ctx: &mut Ctx, dir: &Path, off: &[String]) -> Vec<String> {
    if off.is_empty() {
        return Vec::new();
    }
    let file = claude_json(&ctx.env.home);
    if !ctx.view.exists(&file) {
        ctx.say(format!(
            "warning: Claude has no {} yet, so it does not leave {} off. Start Claude once, then run again",
            short(&file),
            adapters::names(off)
        ));
        return Vec::new();
    }
    let Ok(Some(mut value)) = ctx.read_json(&file) else {
        ctx.say(format!("warning: {} is not valid JSON, so Claude does not leave the servers off", short(&file)));
        return Vec::new();
    };
    let d = dir.display().to_string();
    let have = strings(&value["projects"][&d]["disabledMcpServers"]);
    let add = adapters::minus(off, &have);
    if add.is_empty() {
        return Vec::new();
    }
    let mut all = have;
    all.extend(add.iter().cloned());
    json_paths::set(&mut value, &off_path(&d), json!(all));
    if ctx.write_json(&file, &value).is_err() {
        ctx.say(format!("warning: whystack could not write {}", short(&file)));
        return Vec::new();
    }
    ctx.say(format!("Claude leaves these MCP servers off in {}: {}", short(dir), adapters::names(&add)));
    add
}

fn remove_servers(ctx: &mut Ctx, dir: &Path, owned: &ProjectMode, keep: Option<&Value>) -> Result<Vec<String>, String> {
    let d = dir.display().to_string();
    let file = claude_json(&ctx.env.home);
    let mut kept = Vec::new();
    let mut left = Vec::new();
    for name in &owned.list("claude", "mcp") {
        let now = ctx.read_json(&file).ok().flatten();
        if let Some(want) = keep.and_then(|k| k.get(name))
            && server(&now, &d, name) == Some(want)
        {
            kept.push(name.clone());
            continue;
        }
        if remove(ctx, dir, name) {
            continue;
        }
        let now = ctx.read_json(&file).ok().flatten();
        if now.is_none() || server(&now, &d, name).is_some() {
            left.push(name.clone());
        }
    }
    if left.is_empty() {
        return Ok(kept);
    }
    Err(format!(
        "Claude did not take out these MCP servers of {}: {}. Fix it, then run again",
        short(dir),
        left.join(" ")
    ))
}

impl ModeAdapter for Claude {
    fn id(&self) -> &'static str {
        "claude"
    }

    fn settings(&self) -> Option<OwnedFile> {
        Some(OwnedFile { rel: SETTINGS, remove_empty: false, prune: 0 })
    }

    fn values(&self, pick: &Value) -> Value {
        match adapters::plugin_map(pick, json!(true), json!(false)) {
            Some(map) => json!({ "enabledPlugins": map }),
            None => json!({}),
        }
    }

    fn page_fields(&self, row: &ProjectMode) -> Vec<(&'static str, Value)> {
        let keys = row.agent("claude")["keys"].clone();
        vec![("claudeKeys", if keys.is_null() { json!([]) } else { keys }), ("mcp", json!(row.list("claude", "mcp")))]
    }

    fn ready(&self, ctx: &mut Ctx, _dir: &Path, owned: &ProjectMode) -> Result<(), String> {
        let file = claude_json(&ctx.env.home);
        if !owned.list("claude", "off").is_empty() && !adapters::valid(ctx, &file) {
            return Err(format!(
                "{} is not valid JSON, so whystack cannot undo the mode. Fix the file, then run again",
                short(&file)
            ));
        }
        if !owned.list("claude", "mcp").is_empty() && run_program::find("claude").is_none() {
            return Err("whystack added MCP servers to Claude here, and claude is not on PATH, so whystack cannot undo the mode. Nothing changed".into());
        }
        Ok(())
    }

    fn apply(&self, ctx: &mut Ctx, job: &ModeJob, row: &mut ProjectMode) -> Result<(), String> {
        let keys = &job.values["claude"];
        let file = job.dir.join(SETTINGS);
        if !ctx.view.exists(&file) {
            row.set("claude", "made", true);
        }
        let old = adapters::write_keys(ctx, &file, keys, job.default_of("claude"))?;
        row.set("claude", "old", Some(old));
        row.set(
            "claude",
            "keys",
            Some(json!(keys.as_object().map(|m| m.keys().cloned().collect::<Vec<_>>()).unwrap_or_default())),
        );
        add_servers(ctx, job, row);
        row.set("claude", "off", leave_off(ctx, job.dir, job.mcp_off));
        Ok(())
    }

    fn gone(&self, home: &Path, dir: &Path, owned: &ProjectMode) -> Vec<crate::utils::run_context::Expect> {
        let d = dir.display().to_string();
        owned
            .list("claude", "mcp")
            .into_iter()
            .map(|name| crate::utils::run_context::Expect {
                path: claude_json(home),
                at: vec!["projects".into(), d.clone(), "mcpServers".into(), name],
                value: None,
            })
            .collect()
    }

    fn unuse(
        &self,
        ctx: &mut Ctx,
        dir: &Path,
        owned: &ProjectMode,
        keep: Option<&Value>,
    ) -> Result<Vec<String>, String> {
        let kept = remove_servers(ctx, dir, owned, keep)?;
        let file = claude_json(&ctx.env.home);
        if !owned.list("claude", "off").is_empty()
            && let Some(mut value) = ctx.read_json(&file)?
        {
            let path = off_path(&dir.display().to_string());
            if let Some(list) = json_paths::get(&value, &path).filter(|v| !v.is_null()) {
                let rest = adapters::without(list, &owned.list("claude", "off"));
                json_paths::set(&mut value, &path, json!(rest));
                ctx.write_json(&file, &value)?;
            }
        }
        Ok(kept)
    }

    fn forget(&self, ctx: &mut Ctx, row: &ProjectMode) -> Result<(), String> {
        let d = row.dir.display().to_string();
        let file = claude_json(&ctx.env.home);
        if row.list("claude", "mcp").is_empty() && row.list("claude", "off").is_empty() {
            return Ok(());
        }
        if !ctx.view.exists(&file) && adapters::absent(&file) {
            return Ok(());
        }
        let Ok(Some(mut value)) = ctx.read_json(&file) else {
            ctx.say(format!(
                "warning: {} is not valid JSON or cannot be read, so whystack kept the mode record of the gone folder {}",
                short(&file),
                short(&row.dir)
            ));
            return Err("forget".into());
        };
        if value["projects"][&d].is_null() {
            return Ok(());
        }
        let entry = &mut value["projects"][&d];
        if let Some(servers) = entry.get_mut("mcpServers").and_then(Value::as_object_mut) {
            servers.retain(|k, _| !row.list("claude", "mcp").contains(k));
        }
        if let Some(list) = entry.get("disabledMcpServers").filter(|v| !v.is_null()) {
            entry["disabledMcpServers"] = json!(adapters::without(list, &row.list("claude", "off")));
        }
        if let Some(map) = entry.as_object_mut() {
            if map.get("mcpServers") == Some(&json!({})) {
                map.shift_remove("mcpServers");
            }
            if map.get("disabledMcpServers") == Some(&json!([])) {
                map.remove("disabledMcpServers");
            }
        }
        if value["projects"][&d] == json!({}) {
            json_paths::del(&mut value, &["projects".into(), d.clone()]);
        }
        if ctx.write_json(&file, &value).is_err() {
            ctx.say(format!(
                "warning: whystack could not take the gone folder {} out of {}",
                short(&row.dir),
                short(&file)
            ));
            return Err("forget".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_a_plain_url() {
        assert!(plain_url(&json!({ "type": "http", "url": "https://mcp.example.com/mcp" })));
        assert!(!plain_url(&json!({ "type": "http", "url": "https://mcp.example.com/s/tok3n/mcp" })));
        assert!(!plain_url(&json!({ "command": "x", "env": { "K": "v" } })));
    }
}
