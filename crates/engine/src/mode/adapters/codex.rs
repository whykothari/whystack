use crate::mode::adapters::{self, ModeJob, ModeAdapter, OwnedFile, ValueAsk};
use crate::mode::{Ctx, Trust};
use crate::staged_files;
use whystack_providers::agents::adapters::codex::codex_config;
use whystack_base::json_paths;
use crate::mode::project_modes::ProjectMode;
use whystack_projects::project;
use whystack_stack::find_stack::short;
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

pub struct Codex;

const CONFIG: &str = ".codex/config.toml";

fn trust_path(dir: &str) -> Vec<String> {
    vec!["projects".into(), dir.into()]
}

fn untrust(value: &mut Value, dir: &str) -> bool {
    if value["projects"][dir] != json!({ "trust_level": "trusted" }) {
        return false;
    }
    json_paths::del(value, &trust_path(dir));
    if value["projects"] == json!({}) {
        json_paths::del(value, &["projects".into()]);
    }
    true
}

fn trust(ctx: &mut Ctx, dir: &Path, row: &mut ProjectMode) -> Result<(), String> {
    let home = codex_config(&ctx.env.home);
    let mut cfg = ctx.read_json(&home)?.unwrap_or(json!({}));
    let d = dir.display().to_string();
    if cfg["projects"][&d]["trust_level"] == "trusted" {
        return Ok(());
    }
    json_paths::set(&mut cfg, &["projects".into(), d.clone(), "trust_level".into()], json!("trusted"));
    ctx.write_json(&home, &cfg)?;
    row.set("codex", "trust", true);
    ctx.log_change(&home, "none", &format!("trusted {} for Codex", short(dir)));
    ctx.say("Codex reads .codex/config.toml only in a trusted project, so whystack added this to ~/.codex/config.toml:");
    ctx.raw(format!("  [projects.\"{d}\"]"));
    ctx.raw("  trust_level = \"trusted\"");
    let files: Vec<(PathBuf, Option<String>)> = project::codex_files(dir)
        .into_iter()
        .map(|f| {
            let path = dir.join(f);
            let sum = ctx.view.read(&path).ok().flatten().map(|t| whystack_base::file_hash::sha256(t.as_bytes()));
            (path, sum)
        })
        .collect();
    ctx.domain.trust = Some(Trust { agent: "Codex", config: home.clone(), dir: dir.to_path_buf(), files, listed: project::codex_files });
    Ok(())
}

fn servers(pick: &Value) -> Map<String, Value> {
    pick["mcp"]
        .as_object()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(|(k, mut v)| {
            if let Value::Object(m) = &mut v {
                m.remove("type");
                if let Some(h) = m.remove("headers") {
                    m.insert("http_headers".into(), h);
                }
            }
            (k, v)
        })
        .collect()
}

fn off_map(ctx: &mut Ctx, file: &Path, off: &[String]) -> Result<Map<String, Value>, String> {
    let mut have: Vec<String> = Vec::new();
    for src in [codex_config(&ctx.env.home), file.to_path_buf()] {
        if let Some(v) = ctx.read_json(&src)? {
            have.extend(v["mcp_servers"].as_object().into_iter().flatten().map(|(k, _)| k.clone()));
        }
    }
    Ok(off.iter().filter(|s| have.contains(s)).map(|s| (s.clone(), json!({ "enabled": false }))).collect())
}

fn trust_or_say(ctx: &mut Ctx, job: &ModeJob, row: &mut ProjectMode) -> Result<(), String> {
    let shown = short(job.dir);
    if job.codex_trust == "untrusted" {
        ctx.say(format!(
            "Codex marks {shown} untrusted, so it does not read .codex/config.toml. whystack keeps that choice: change it in ~/.codex/config.toml"
        ));
    } else if job.ask.only && job.codex_trust.is_empty() && !job.tracked.is_empty() {
        ctx.say(format!(
            "warning: the project has {}, so whystack does not trust it in Codex, and Codex does not get the mode here",
            job.tracked.join(" ")
        ));
    } else if job.ask.no_trust && job.codex_trust.is_empty() {
        ctx.say(format!("you chose not to trust {shown} in Codex, so Codex does not get the mode there"));
    } else {
        trust(ctx, job.dir, row)?;
    }
    Ok(())
}

impl ModeAdapter for Codex {
    fn id(&self) -> &'static str {
        "codex"
    }

    fn settings(&self) -> Option<OwnedFile> {
        Some(OwnedFile { rel: CONFIG, remove_empty: true, prune: 1 })
    }

    fn values(&self, ctx: &Ctx, ask: &ValueAsk) -> Value {
        let mut keys = ask.cfg.get("codex").cloned().unwrap_or(json!({}));
        let servers = servers(ask.pick);
        if !servers.is_empty()
            && let Value::Object(m) = &mut keys
        {
            m.insert("mcp_servers".into(), Value::Object(servers));
        }
        if !ask.domains.is_empty() {
            let prefs = ctx.env.stack.stack_prefs("codex").ok();
            let mut proxy = prefs.and_then(|p| p["features"]["network_proxy"].as_object().cloned()).unwrap_or_default();
            proxy.insert("enabled".into(), json!(true));
            let allow: Map<String, Value> = ask.domains.iter().map(|d| (d.clone(), json!("allow"))).collect();
            proxy.insert("domains".into(), Value::Object(allow));
            keys = json_paths::merge(&keys, &json!({ "features": { "network_proxy": Value::Object(proxy) } }));
        }
        if let Some(map) = adapters::plugin_map(ask.pick, json!({ "enabled": true }), json!({ "enabled": false })) {
            keys = json_paths::merge(&keys, &json!({ "plugins": map }));
        }
        keys
    }

    fn page_fields(&self, row: &ProjectMode) -> Vec<(&'static str, Value)> {
        vec![("codex", json!(row.flag("codex", "file")))]
    }

    fn ready(&self, ctx: &mut Ctx, _dir: &Path, owned: &ProjectMode) -> Result<(), String> {
        let home_cfg = codex_config(&ctx.env.home);
        if !owned.flag("codex", "trust") || !ctx.view.exists(&home_cfg) {
            return Ok(());
        }
        if ctx.read_json(&home_cfg).is_err() {
            return Err("~/.codex/config.toml is not valid TOML, so whystack cannot undo the mode. Fix the file, then run again".into());
        }
        let new = ctx.env.home.join(".codex/config.toml.new");
        if new.exists() && !new.is_file() {
            return Err("~/.codex/config.toml.new is in the way, so whystack cannot undo the mode. Remove it, then run again".into());
        }
        if !staged_files::writable(&ctx.env.home.join(".codex")) {
            return Err("~/.codex is read-only, so whystack cannot undo the mode. Nothing changed".into());
        }
        Ok(())
    }

    fn apply(&self, ctx: &mut Ctx, job: &ModeJob, row: &mut ProjectMode) -> Result<(), String> {
        let file = job.dir.join(CONFIG);
        let off = off_map(ctx, &file, job.mcp_off)?;
        let mut keys = job.values["codex"].clone();
        if !off.is_empty() {
            keys = json_paths::merge(&keys, &json!({ "mcp_servers": off }));
        }
        if keys == json!({}) {
            return Ok(());
        }
        row.set("codex", "old", Some(adapters::write_keys(ctx, &file, &keys, job.default_of("codex"))?));
        row.set("codex", "file", true);
        trust_or_say(ctx, job, row)
    }

    fn unuse(&self, ctx: &mut Ctx, dir: &Path, owned: &ProjectMode, _keep: Option<&Value>) -> Result<Vec<String>, String> {
        let home_cfg = codex_config(&ctx.env.home);
        if owned.flag("codex", "trust")
            && let Some(mut value) = ctx.read_json(&home_cfg)?
            && untrust(&mut value, &dir.display().to_string())
        {
            ctx.write_json(&home_cfg, &value)?;
        }
        Ok(Vec::new())
    }

    fn forget(&self, ctx: &mut Ctx, row: &ProjectMode) -> Result<(), String> {
        let home_cfg = codex_config(&ctx.env.home);
        if !row.flag("codex", "trust") || !ctx.view.exists(&home_cfg) {
            return Ok(());
        }
        let Ok(Some(mut value)) = ctx.read_json(&home_cfg) else {
            ctx.say(format!(
                "warning: {} is not valid TOML, so whystack kept the mode record of the gone folder {}",
                short(&home_cfg),
                short(&row.dir)
            ));
            return Err("forget".into());
        };
        if untrust(&mut value, &row.dir.display().to_string()) {
            ctx.write_json(&home_cfg, &value)?;
        }
        Ok(())
    }
}
