use crate::Act;
use crate::mode::Ctx;
use crate::mode::adapters::{self, ModeAdapter, ModeJob, OwnedFile};
use crate::mode::project_modes::ProjectMode;
use crate::mode::skip_loaded::Loaded;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use whystack_base::json_paths;
use whystack_base::run_program;
use whystack_base::run_program::Spec;
use whystack_providers::agents::adapters::claude::{claude_json, claude_settings};
use whystack_stack::find_stack::short;
use whystack_stack::stack_files::strings;

const CODEX_ONLY: [&str; 1] = ["openai-curated"];

pub struct Claude;

fn remove(ctx: &mut Ctx, dir: &Path, name: &str) -> bool {
    let file = claude_json(&ctx.env.home);
    let Ok(copy) = ctx.view.at(&file) else {
        return false;
    };
    let config = copy.parent().map(Path::to_path_buf).unwrap_or_default();
    let args = ["mcp", "remove", "--scope", "local", name];
    let mut spec = Spec::new("claude");
    spec.args(args).env("CLAUDE_CONFIG_DIR", &config).current_dir(dir);
    let ok = run_program::run(&spec).is_ok_and(|o| o.ok);
    if ok {
        ctx.acts.push(Act::Run {
            program: "claude".into(),
            args: args.map(str::to_string).to_vec(),
            dir: Some(dir.to_path_buf()),
            stdin: None,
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

fn remove_servers(ctx: &mut Ctx, dir: &Path, owned: &ProjectMode) -> Result<(), String> {
    let d = dir.display().to_string();
    let file = claude_json(&ctx.env.home);
    let mut left = Vec::new();
    for name in &owned.list("claude", "mcp") {
        if remove(ctx, dir, name) {
            continue;
        }
        let now = ctx.read_json(&file).ok().flatten();
        if now.is_none() || server(&now, &d, name).is_some() {
            left.push(name.clone());
        }
    }
    if left.is_empty() {
        return Ok(());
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

    fn skill_folder(&self) -> Option<&'static str> {
        Some(".claude")
    }

    fn settings(&self) -> Option<OwnedFile> {
        Some(OwnedFile { rel: SETTINGS, remove_empty: false, prune: 0 })
    }

    fn values(&self, pick: &Value) -> Value {
        let mut pick = pick.clone();
        for key in ["plugins", "offPlugins"] {
            let kept =
                strings(&pick[key]).into_iter().filter(|p| !CODEX_ONLY.iter().any(|m| p.ends_with(&format!("@{m}"))));
            pick[key] = json!(kept.collect::<Vec<_>>());
        }
        match adapters::plugin_map(&pick, json!(true), json!(false)) {
            Some(map) => json!({ "enabledPlugins": map }),
            None => json!({}),
        }
    }

    fn loaded(&self, ctx: &mut Ctx, dir: &Path) -> Loaded {
        let own = claude_settings(&ctx.env.home);
        let mut settings = json!({});
        for file in [own, dir.join(".claude/settings.json"), dir.join(".claude/settings.local.json")] {
            settings = json_paths::merge(&settings, &ctx.read_json(&file).ok().flatten().unwrap_or(json!({})));
        }
        let ids = |key: &str, value: Value| {
            let all = settings[key].as_object().into_iter().flatten();
            all.filter(|(_, v)| **v == value).map(|(id, _)| id.clone()).collect::<BTreeSet<_>>()
        };
        Loaded {
            plugins: ids("enabledPlugins", json!(true)).into_iter().collect(),
            skills: adapters::loaded(dir, &ctx.env.home, ".claude"),
            off: ids("skillOverrides", json!("off")),
            off_folders: BTreeSet::new(),
        }
    }

    fn plugin_folder(&self, home: &Path, id: &str) -> Option<PathBuf> {
        let list = claude_settings(home).with_file_name("plugins").join("installed_plugins.json");
        let list: Value = serde_json::from_str(&std::fs::read_to_string(list).ok()?).ok()?;
        let paths = list["plugins"][id].as_array()?.iter().filter_map(|p| p["installPath"].as_str());
        paths.map(PathBuf::from).find(|path| path.is_dir())
    }

    fn can_turn_off(&self, _skill: &Path, _dir: &Path) -> bool {
        true
    }

    fn skills_off(&self, skills: &BTreeSet<PathBuf>) -> Value {
        if skills.is_empty() {
            return json!({});
        }
        let names = skills.iter().filter_map(|skill| skill.file_name());
        let off: serde_json::Map<_, _> = names.map(|n| (n.to_string_lossy().into_owned(), json!("off"))).collect();
        json!({ "skillOverrides": off })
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

    fn unuse(&self, ctx: &mut Ctx, dir: &Path, owned: &ProjectMode) -> Result<(), String> {
        remove_servers(ctx, dir, owned)?;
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
        Ok(())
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
