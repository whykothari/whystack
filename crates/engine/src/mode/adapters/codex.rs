use crate::mode::adapters::{self, ModeAdapter, ModeJob, OwnedFile};
use crate::mode::project_modes::ProjectMode;
use crate::mode::skip_loaded::Loaded;
use crate::mode::{Ctx, Trust};
use crate::staged_files;
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use whystack_base::json_paths;
use whystack_projects::project;
use whystack_providers::agents::adapters::codex::codex_config;
use whystack_stack::find_stack::short;
use whystack_stack::stack_files::strings;

pub struct Codex;

const CONFIG: &str = ".codex/config.toml";
const SKILLS_OFF: &str = "skillsOff";

fn switches() -> Vec<String> {
    vec!["skills".into(), "config".into()]
}

fn real(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

fn turn_off(value: &mut Value, files: &[String]) {
    let mut list = value["skills"]["config"].as_array().cloned().unwrap_or_default();
    list.extend(files.iter().map(|file| json!({ "path": file, "enabled": false })));
    json_paths::set(value, &switches(), json!(list));
}

fn turn_back_on(value: &mut Value, files: &[String]) -> bool {
    let Some(list) = json_paths::get(value, &switches()).and_then(Value::as_array) else {
        return false;
    };
    let ours = |item: &&Value| files.iter().any(|file| **item == json!({ "path": file, "enabled": false }));
    let rest: Vec<Value> = list.iter().filter(|item| !ours(item)).cloned().collect();
    if rest.len() == list.len() {
        return false;
    }
    if !rest.is_empty() {
        json_paths::set(value, &switches(), json!(rest));
        return true;
    }
    json_paths::del(value, &switches());
    if value["skills"] == json!({}) {
        json_paths::del(value, &["skills".into()]);
    }
    true
}

fn wrote_home(row: &ProjectMode) -> bool {
    row.flag("codex", "trust") || !row.list("codex", SKILLS_OFF).is_empty()
}

fn undo_home(value: &mut Value, dir: &str, row: &ProjectMode) -> bool {
    let trust = row.flag("codex", "trust") && untrust(value, dir);
    turn_back_on(value, &row.list("codex", SKILLS_OFF)) || trust
}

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
    ctx.say(
        "Codex reads .codex/config.toml only in a trusted project, so whystack added this to ~/.codex/config.toml:",
    );
    ctx.raw(format!("  [projects.\"{d}\"]"));
    ctx.raw("  trust_level = \"trusted\"");
    let mut listed = project::codex_files(dir);
    if !listed.iter().any(|f| f == CONFIG) && ctx.view.exists(&dir.join(CONFIG)) {
        listed.push(CONFIG.to_string());
    }
    let files: Vec<(PathBuf, Option<String>)> = listed
        .into_iter()
        .map(|f| {
            let path = dir.join(f);
            let sum = crate::mode::mode_file::bytes_sum(ctx, &path);
            (path, sum)
        })
        .collect();
    ctx.domain.trust = Some(Trust {
        agent: "Codex",
        config: home.clone(),
        dir: dir.to_path_buf(),
        files,
        listed: project::codex_files,
    });
    Ok(())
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

    fn skill_folder(&self) -> Option<&'static str> {
        Some(".agents")
    }

    fn settings(&self) -> Option<OwnedFile> {
        Some(OwnedFile { rel: CONFIG, remove_empty: true, prune: 1 })
    }

    fn values(&self, pick: &Value) -> Value {
        let mut keys = Map::new();
        if let Some(map) = adapters::plugin_map(pick, json!({ "enabled": true }), json!({ "enabled": false })) {
            keys.insert("plugins".into(), map);
        }
        Value::Object(keys)
    }

    fn loaded(&self, ctx: &mut Ctx, dir: &Path) -> Loaded {
        let config = ctx.read_json(&codex_config(&ctx.env.home)).ok().flatten().unwrap_or_default();
        let plugins = config["plugins"].as_object().into_iter().flatten();
        let on = plugins.filter(|(_, plugin)| plugin["enabled"] == true).map(|(id, _)| id.clone());
        let skills = config["skills"]["config"].as_array().into_iter().flatten();
        let off: Vec<&Value> = skills.filter(|s| s["enabled"] == false).collect();
        let folder = |s: &&Value| {
            let path = Path::new(s["path"].as_str()?);
            Some(real(if path.ends_with("SKILL.md") { path.parent()? } else { path }))
        };
        Loaded {
            plugins: on.collect(),
            off: off.iter().filter_map(|s| s["name"].as_str().map(str::to_string)).collect(),
            off_folders: off.iter().filter_map(folder).collect(),
            skills: adapters::loaded(dir, &ctx.env.home, ".agents"),
        }
    }

    fn can_turn_off(&self, skill: &Path, dir: &Path) -> bool {
        real(skill).starts_with(real(dir))
    }

    fn skills_off(&self, skills: &BTreeSet<PathBuf>) -> Value {
        if skills.is_empty() {
            return json!({});
        }
        json!({ SKILLS_OFF: skills.iter().map(|skill| real(skill).join("SKILL.md")).collect::<Vec<_>>() })
    }

    fn plugin_folder(&self, home: &Path, id: &str) -> Option<PathBuf> {
        whystack_providers::plugins::codex_plugin_folder(home, id)
    }

    fn page_fields(&self, row: &ProjectMode) -> Vec<(&'static str, Value)> {
        vec![("codex", json!(row.flag("codex", "file")))]
    }

    fn ready(&self, ctx: &mut Ctx, _dir: &Path, owned: &ProjectMode) -> Result<(), String> {
        let home_cfg = codex_config(&ctx.env.home);
        if !wrote_home(owned) || !ctx.view.exists(&home_cfg) {
            return Ok(());
        }
        if ctx.read_json(&home_cfg).is_err() {
            return Err("~/.codex/config.toml is not valid TOML, so whystack cannot undo the mode. Fix the file, then run again".into());
        }
        let new = ctx.env.home.join(".codex/config.toml.new");
        if new.exists() && !new.is_file() {
            return Err(
                "~/.codex/config.toml.new is in the way, so whystack cannot undo the mode. Remove it, then run again"
                    .into(),
            );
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
        let skills = strings(&keys[SKILLS_OFF]);
        json_paths::del(&mut keys, &[SKILLS_OFF.into()]);
        if !off.is_empty() {
            keys = json_paths::merge(&keys, &json!({ "mcp_servers": off }));
        }
        if keys == json!({}) {
            return Ok(());
        }
        row.set("codex", "old", Some(adapters::write_keys(ctx, &file, &keys, job.default_of("codex"))?));
        row.set("codex", "file", true);
        trust_or_say(ctx, job, row)?;
        let home = codex_config(&ctx.env.home);
        let mut config = ctx.read_json(&home)?.unwrap_or(json!({}));
        if !skills.is_empty() && config["projects"][job.dir.display().to_string()]["trust_level"] == "trusted" {
            turn_off(&mut config, &skills);
            ctx.write_json(&home, &config)?;
            row.set("codex", SKILLS_OFF, skills);
        }
        Ok(())
    }

    fn unuse(&self, ctx: &mut Ctx, dir: &Path, owned: &ProjectMode) -> Result<(), String> {
        let home_cfg = codex_config(&ctx.env.home);
        if wrote_home(owned)
            && let Some(mut value) = ctx.read_json(&home_cfg)?
            && undo_home(&mut value, &dir.display().to_string(), owned)
        {
            ctx.write_json(&home_cfg, &value)?;
        }
        Ok(())
    }

    fn forget(&self, ctx: &mut Ctx, row: &ProjectMode) -> Result<(), String> {
        let home_cfg = codex_config(&ctx.env.home);
        if !wrote_home(row) || (!ctx.view.exists(&home_cfg) && adapters::absent(&home_cfg)) {
            return Ok(());
        }
        let Ok(Some(mut value)) = ctx.read_json(&home_cfg) else {
            ctx.say(format!(
                "warning: {} is not valid TOML or cannot be read, so whystack kept the mode record of the gone folder {}",
                short(&home_cfg),
                short(&row.dir)
            ));
            return Err("forget".into());
        };
        if undo_home(&mut value, &row.dir.display().to_string(), row) {
            ctx.write_json(&home_cfg, &value)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_back_only_its_own_skill_switches() {
        let mine = json!([{ "name": "x", "enabled": false }]);
        for before in [json!({ "model": "m" }), json!({ "skills": { "config": mine } })] {
            let mut value = before.clone();
            turn_off(&mut value, &["/p/a/SKILL.md".into()]);
            assert_ne!(value, before);
            let mut row = ProjectMode::new(Path::new("/p"));
            assert!(!wrote_home(&row));
            row.set("codex", SKILLS_OFF, vec!["/p/a/SKILL.md".to_string()]);
            assert!(wrote_home(&row) && undo_home(&mut value, "/p", &row));
            assert_eq!(value, before);
        }
    }
}
