use super::super::register_plugins::act;
use super::*;
use crate::staged_files::{self, Edit};
use crate::utils::run_acts::{agent_list, listed};
use serde_json::Map;
use whystack_providers::plugins::{read_claude, read_config, read_json, run, same_dir};
use whystack_stack::find_stack::short;

pub struct Claude;

pub fn edit_map(
    dir: &Path,
    path: &Path,
    key: &str,
    note: &str,
    change: impl FnOnce(&mut Map<String, Value>),
) -> Result<(), String> {
    let text = Some(read_config(path)?).filter(|t| !t.trim().is_empty()).unwrap_or_else(|| "{}".into());
    let mut value: Value =
        serde_json::from_str(&text).map_err(|e| format!("{} is not valid JSON: {e}", short(path)))?;
    let object = value.as_object_mut().ok_or_else(|| format!("{} is not a JSON object", short(path)))?;
    let before = object.clone();
    let mut part = object.get(key).and_then(Value::as_object).cloned().unwrap_or_default();
    change(&mut part);
    if part.is_empty() {
        object.shift_remove(key);
    } else {
        object.insert(key.to_string(), json!(part));
    }
    if *object == before {
        return Ok(());
    }
    let text = serde_json::to_string_pretty(&value).map_err(|e| e.to_string())? + "\n";
    staged_files::save(Edit::project(HISTORY, dir, note).write(path, &text, 0o600))
}

fn switch_skills(skills: &mut Map<String, Value>, shared: &Value, names: &[&str], on: bool) {
    for name in names {
        if !on {
            skills.insert(name.to_string(), json!("off"));
        } else if shared["skillOverrides"][name] == "off" {
            skills.insert(name.to_string(), json!("on"));
        } else {
            skills.shift_remove(*name);
        }
    }
}

impl PluginAdapter for Claude {
    fn id(&self) -> &'static str {
        "claude"
    }

    fn read(&self, home: &Path, m: &Market, repo: &Path) -> Agent {
        read_claude(home, m, repo)
    }

    fn add(&self, home: &Path, id: &str) -> Result<(), String> {
        run_noted("claude", home, &["plugin", "install", id, "--scope", "user"])?;
        run("claude", home, &["plugin", "disable", id, "--scope", "user"])
    }

    fn remove(&self, home: &Path, id: &str) -> Result<(), String> {
        run_noted("claude", home, &["plugin", "uninstall", id, "--scope", "user"])
    }

    fn set_every(&self, home: &Path, id: &str, on: bool) -> Result<(), String> {
        let verb = if on { "enable" } else { "disable" };
        run("claude", home, &["plugin", verb, id, "--scope", "user"])
    }

    fn project_file(&self, dir: &Path) -> PathBuf {
        dir.join(".claude/settings.local.json")
    }

    fn set_project(&self, _home: &Path, dir: &Path, id: &str, on: Option<bool>) -> Result<(), String> {
        match on {
            Some(on) => {
                let verb = if on { "enable" } else { "disable" };
                run("claude", dir, &["plugin", verb, id, "--scope", "local"])
            }
            None => {
                let note = format!("cleared the project setting of {id}");
                edit_map(dir, &self.project_file(dir), "enabledPlugins", &note, |plugins| {
                    plugins.shift_remove(id);
                })
            }
        }
    }

    fn set_skills(&self, _home: &Path, dir: &Path, names: &[&str], on: bool) -> Result<(), String> {
        let shared = read_json(&dir.join(".claude/settings.json"));
        let note = format!("turned {} {}", if on { "on" } else { "off" }, names.join(", "));
        edit_map(dir, &self.project_file(dir), "skillOverrides", &note, |skills| {
            switch_skills(skills, &shared, names, on)
        })
    }

    fn register<X: Default>(&self, ctx: &mut Ctx<X>, job: &Register) -> Result<bool, String> {
        let (market, repo) = (job.market, job.repo);
        let repo_text = repo.display().to_string();
        let Some(markets) = agent_list(ctx, "claude", &["plugin", "marketplace", "list", "--json"]) else {
            return Ok(true);
        };
        let Some(have) = agent_list(ctx, "claude", &["plugin", "list", "--json"]) else { return Ok(true) };
        let source = listed(markets)
            .as_array()
            .into_iter()
            .flatten()
            .find(|m| m["name"] == market)
            .map(|m| m["path"].as_str().or(m["source"].as_str()).unwrap_or("").to_string())
            .unwrap_or_default();
        let mut skip = false;
        if source.is_empty() {
            act(ctx, "claude", &["plugin", "marketplace", "add", &repo_text]);
        } else if !same_dir(&source, repo) {
            ctx.say(format!("claude has a marketplace named {market} from {source}, not from {repo_text}, so whystack leaves it and installs no plugins in Claude. Remove it with: claude plugin marketplace remove {market}"));
            skip = true;
        } else {
            act(ctx, "claude", &["plugin", "marketplace", "update", market]);
        }
        let have = listed(have);
        let have: Vec<String> =
            have.as_array().into_iter().flatten().filter_map(|p| p["id"].as_str().map(str::to_string)).collect();
        for name in job.names.iter().filter(|_| !skip) {
            let id = format!("{name}@{market}");
            if have.contains(&id) {
                if !job.changed.contains(name) {
                    continue;
                }
                act(ctx, "claude", &["plugin", "uninstall", &id, "--scope", "user"]);
            }
            act(ctx, "claude", &["plugin", "install", &id, "--scope", "user"]);
        }
        let file = whystack_providers::agents::adapters::claude::claude_settings(&ctx.env.home);
        let mut value = ctx.read_json(&file)?.unwrap_or(json!({}));
        if !ctx.view.exists(&file) {
            ctx.view.write_mode(&file, "{}\n", 0o644)?;
        }
        if !skip {
            let own = ctx.env.stack.stack_prefs("claude").unwrap_or_default();
            for name in job.names {
                let id = format!("{name}@{market}");
                let on = own["enabledPlugins"][&id].as_bool().unwrap_or(false);
                let key = vec!["enabledPlugins".to_string(), id];
                json_paths::set(&mut value, &key, json!(on));
                ctx.view.keep(&file, key);
            }
            ctx.write_json(&file, &value)?;
        }
        Ok(skip)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_skill_switch_goes_back_to_the_shared_setting() {
        let shared = json!({"skillOverrides":{"team":"off"}});
        let mut skills = Map::from_iter([("mine".to_string(), json!("off"))]);
        switch_skills(&mut skills, &shared, &["pr", "team"], false);
        assert_eq!(json!(skills), json!({"mine":"off","pr":"off","team":"off"}));
        switch_skills(&mut skills, &shared, &["pr", "team"], true);
        assert_eq!(json!(skills), json!({"mine":"off","team":"on"}));
    }
}
