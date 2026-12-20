use super::*;
use crate::staged_files::{self, Edit};
use whystack_providers::mcp_servers::sync::*;
use whystack_providers::plugins::{config_lock, read_config};

pub struct Codex;

fn has_table(parsed: &toml::Table, name: &str) -> bool {
    parsed.get("mcp_servers").and_then(|t| t.get(name)).is_some_and(toml::Value::is_table)
}

fn enable(home: &Path, name: &str, on: bool) -> Result<(), String> {
    let path = codex_config(home);
    let _lock = config_lock();
    let text = read_config(&path)?;
    let parsed: toml::Table =
        toml::from_str(&text).map_err(|e| format!("~/.codex/config.toml is not valid TOML: {e}"))?;
    if !has_table(&parsed, name) {
        return Err(format!("Codex keeps {name} outside ~/.codex/config.toml, so the page cannot change it"));
    }
    let value = (!on).then_some(json!(false));
    staged_files::set_toml_key(HISTORY, None, &path, ["mcp_servers", name, "enabled"], value)
}

fn add(home: &Path, name: &str, server: &Server) -> Result<(), String> {
    let path = codex_config(home);
    let table = codex_table(name, server)?;
    let _lock = config_lock();
    let old = read_config(&path)?;
    let mut new = old.trim_end().to_string();
    if !new.is_empty() {
        new.push_str("\n\n");
    }
    new.push_str(&table);
    let parsed: toml::Table =
        toml::from_str(&new).map_err(|e| format!("the new table would break ~/.codex/config.toml: {e}"))?;
    if !has_table(&parsed, name) {
        return Err(format!("the page could not add {name} to ~/.codex/config.toml"));
    }
    let note = format!("added the MCP server {name} to Codex");
    staged_files::save(Edit::computer(HISTORY, &note).write(&path, &new, 0o600))
}

impl ServerAdapter for Codex {
    fn project(&self, home: &Path, dir: &Path, name: &str, on: bool) -> Result<(), String> {
        if !whystack_providers::plugins::codex_trusted(home, dir) {
            return Err("Trust this project in Codex first.".into());
        }
        let path = dir.join(".codex/config.toml");
        whystack_projects::files::no_links_between(dir, &path)?;
        if path.is_symlink() {
            return Err("The project config is a link.".into());
        }
        let _lock = config_lock();
        staged_files::set_toml_key(HISTORY, Some(dir), &path, ["mcp_servers", name, "enabled"], Some(json!(on)))
    }

    fn id(&self) -> &'static str {
        "codex"
    }

    fn toggle(&self, job: Toggle, on: bool) -> Result<(), String> {
        let name = job.name;
        if let Some(server) = job.mine {
            if !on && let Some(why) = off_blocker(self.id(), name, server, None) {
                return Err(format!("The page does not turn {name} off: {why}."));
            }
            enable(job.home, name, on)
        } else if on {
            let (server, _) = server_to_add(self.id(), name, &job.all)?;
            add(job.home, name, &server)
        } else {
            Err(format!("Codex has no server named {name}"))
        }
    }
}
