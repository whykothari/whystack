use super::super::register_plugins::act;
use super::super::switch_plugins::edit_toml;
use super::*;
use crate::utils::run_acts::agent_list;
use whystack_providers::agents::adapters::codex::codex_config;
use whystack_providers::plugins::{codex_trusted, read_codex, same_dir};

pub struct Codex;

impl PluginAdapter for Codex {
    fn id(&self) -> &'static str {
        "codex"
    }

    fn read(&self, home: &Path, m: &Market, repo: &Path) -> Agent {
        read_codex(home, m, repo)
    }

    fn add(&self, home: &Path, id: &str) -> Result<(), String> {
        run_noted("codex", home, &["plugin", "add", id])?;
        edit_toml(None, &codex_config(home), ["plugins", id, "enabled"], Some(json!(false)))
    }

    fn remove(&self, home: &Path, id: &str) -> Result<(), String> {
        run_noted("codex", home, &["plugin", "remove", id])
    }

    fn set_every(&self, home: &Path, id: &str, on: bool) -> Result<(), String> {
        edit_toml(None, &codex_config(home), ["plugins", id, "enabled"], Some(json!(on)))
    }

    fn project_file(&self, dir: &Path) -> PathBuf {
        dir.join(".codex/config.toml")
    }

    fn set_project(&self, home: &Path, dir: &Path, id: &str, on: Option<bool>) -> Result<(), String> {
        if on.is_some() && !codex_trusted(home, dir) {
            return Err("trust this project in Codex first, with the Trust button on this page".into());
        }
        edit_toml(Some(dir), &self.project_file(dir), ["plugins", id, "enabled"], on.map(|b| json!(b)))
    }

    fn has_trust(&self) -> bool {
        true
    }

    fn trust(&self, home: &Path, dir: &Path) -> Result<(), String> {
        if codex_trusted(home, dir) {
            return Ok(());
        }
        let path = dir.to_string_lossy();
        edit_toml(None, &codex_config(home), ["projects", &path, "trust_level"], Some(json!("trusted")))
    }

    fn register<X: Default>(&self, ctx: &mut Ctx<X>, job: &Register) -> Result<bool, String> {
        let (market, repo) = (job.market, job.repo);
        let repo_text = repo.display().to_string();
        let mut skip = false;
        let agents = repo.join(".agents/plugins/marketplace.json");
        if agents.is_file()
            && whystack_stack::stack_files::read_json(&agents)
                .ok()
                .and_then(|v| v["name"].as_str().map(str::to_string))
                .as_deref()
                != Some(market)
        {
            ctx.say(format!("the Codex marketplace of the stack has another name than the Claude one, {market}, so whystack installs no plugins in Codex. Give both one name"));
            skip = true;
        }
        let Some(markets) = agent_list(ctx, "codex", &["plugin", "marketplace", "list"]) else { return Ok(true) };
        let source = markets
            .lines()
            .find_map(|l| {
                let mut parts = l.splitn(2, [' ', '\t']);
                (parts.next() == Some(market)).then(|| parts.next().unwrap_or("").trim_start().to_string())
            })
            .unwrap_or_default();
        if skip {
        } else if source.is_empty() {
            act(ctx, "codex", &["plugin", "marketplace", "add", &repo_text]);
        } else if !same_dir(&source, repo) {
            ctx.say(format!("codex has a marketplace named {market} from {source}, not from {repo_text}, so whystack leaves it and installs no plugins in Codex. Remove it with: codex plugin marketplace remove {market}"));
            skip = true;
        }
        let file = codex_config(&ctx.env.home);
        let have = ctx.read_json(&file)?.unwrap_or(json!({}));
        for name in job.names.iter().filter(|_| !skip) {
            let id = format!("{name}@{market}");
            if !have["plugins"][&id].is_null() {
                if !job.changed.contains(name) {
                    continue;
                }
                act(ctx, "codex", &["plugin", "remove", &id]);
            }
            act(ctx, "codex", &["plugin", "add", &id]);
        }
        if !skip {
            let mut cfg = ctx.read_json(&file)?.unwrap_or(json!({}));
            let own = ctx.env.stack.stack_prefs("codex").unwrap_or_default();
            for name in job.names {
                let id = format!("{name}@{market}");
                let on = own["plugins"][&id]["enabled"].as_bool().unwrap_or(false);
                let key = vec!["plugins".to_string(), id];
                json_paths::set(&mut cfg, &key, json!({ "enabled": on }));
                ctx.view.keep(&file, key);
            }
            ctx.write_json(&file, &cfg)?;
        }
        Ok(skip)
    }
}
