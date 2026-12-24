use super::super::register_plugins::{act, same_dir};
use super::*;
use crate::staged_files::{self, Edit};
use crate::utils::run_acts::run_text;
use whystack_providers::plugins::{read_claude, run};
use whystack_stack::find_stack::short;

pub struct Claude;

fn clear_project(dir: &Path, id: &str) -> Result<(), String> {
    let path = dir.join(".claude/settings.local.json");
    let Ok(text) = fs::read_to_string(&path) else {
        return Ok(());
    };
    let mut value: Value =
        serde_json::from_str(&text).map_err(|e| format!("{} is not valid JSON: {e}", short(&path)))?;
    let Some(plugins) = value["enabledPlugins"].as_object_mut() else {
        return Ok(());
    };
    if plugins.shift_remove(id).is_none() {
        return Ok(());
    }
    if plugins.is_empty()
        && let Some(object) = value.as_object_mut()
    {
        object.shift_remove("enabledPlugins");
    }
    let text = serde_json::to_string_pretty(&value).map_err(|e| e.to_string())? + "\n";
    let note = format!("cleared the project setting of {id}");
    staged_files::save(Edit::project(HISTORY, dir, &note).write(&path, &text, 0o600))
}

fn listed(text: String) -> Value {
    serde_json::from_str(&text).unwrap_or(json!([]))
}

impl PluginAdapter for Claude {
    fn id(&self) -> &'static str {
        "claude"
    }

    fn read(&self, home: &Path, m: &Market, repo: &Path) -> Agent {
        read_claude(home, m, repo)
    }

    fn add(&self, home: &Path, id: &str) -> Result<(), String> {
        run("claude", home, &["plugin", "install", id, "--scope", "user"])?;
        run("claude", home, &["plugin", "disable", id, "--scope", "user"])
    }

    fn remove(&self, home: &Path, id: &str) -> Result<(), String> {
        run("claude", home, &["plugin", "uninstall", id, "--scope", "user"])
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
            None => clear_project(dir, id),
        }
    }

    fn register<X: Default>(&self, ctx: &mut Ctx<X>, job: &Register) -> Result<bool, String> {
        let (market, repo) = (job.market, job.repo);
        let repo_text = repo.display().to_string();
        let markets = listed(run_text("claude", &["plugin", "marketplace", "list", "--json"]));
        let source = markets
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
        let have = listed(run_text("claude", &["plugin", "list", "--json"]));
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
