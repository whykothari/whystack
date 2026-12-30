use super::*;
use crate::plugins::{
    adapters::{self, PluginAdapter},
    run_noted,
    switch_plugins::edit_toml,
};
use whystack_providers::plugins::{read_json, read_toml, run};

pub(super) enum Live {
    Plugin { agent: String, id: String, on: bool },
    Refresh { id: String },
    Entry { key: String, on: bool },
}

struct Installed {
    there: bool,
    on: Option<bool>,
}

fn installed(home: &Path, agent: &str, id: &str) -> Installed {
    if agent == "claude" {
        let settings = Claude.settings(home);
        let list = read_json(&settings.with_file_name("plugins").join("installed_plugins.json"));
        let there = list["plugins"][id].as_array().into_iter().flatten().any(|i| i["scope"] == "user");
        return Installed { there, on: read_json(&settings)["enabledPlugins"][id].as_bool() };
    }
    let config = Codex.settings(home);
    let table = &read_toml(&config)["plugins"][id];
    let (name, market) = id.split_once('@').unwrap_or((id, ""));
    let cache = config.with_file_name("plugins").join("cache").join(market).join(name);
    Installed { there: table.is_object() && cache.is_dir(), on: table["enabled"].as_bool() }
}

fn install(home: &Path, stack: Option<&Path>, adapter: &dyn PluginAdapter, id: &str) -> Result<(), String> {
    let agent = adapter.id();
    match facts::market_to_add(home, stack, agent, id)? {
        Some(source) => run_noted(agent, home, &["plugin", "marketplace", "add", &source])?,
        None if agent == "claude" => {
            let market = id.split_once('@').map_or(id, |(_, market)| market);
            run(agent, home, &["plugin", "marketplace", "update", market])?;
        }
        None => (),
    }
    adapter.add(home, id)
}

fn plugin(home: &Path, stack: Option<&Path>, agent: &str, id: &str, on: bool) -> Result<(), String> {
    let adapter = adapters::find(agent).ok_or_else(|| format!("whystack cannot change plugins in {agent}"))?;
    let mut now = installed(home, agent, id);
    if !now.there {
        if !on {
            return Ok(());
        }
        install(home, stack, adapter, id)?;
        now = installed(home, agent, id);
    }
    if now.on == Some(on) { Ok(()) } else { adapter.set_every(home, id, on) }
}

fn refresh(home: &Path, stack: Option<&Path>, id: &str) -> Result<(), String> {
    for agent in ["claude", "codex"] {
        let now = installed(home, agent, id);
        let Some(adapter) = adapters::find(agent).filter(|_| now.there) else {
            continue;
        };
        adapter.remove(home, id)?;
        install(home, stack, adapter, id)?;
        if now.on != Some(false) {
            adapter.set_every(home, id, true)?;
        }
    }
    Ok(())
}

impl Live {
    pub fn ready(&self) -> Result<(), String> {
        match self {
            Self::Plugin { agent, on: true, .. } => whystack_providers::agents::connected_agents::require(agent),
            _ => Ok(()),
        }
    }

    pub fn run(&self, home: &Path, stack: Option<&Path>) -> Result<(), String> {
        match self {
            Self::Plugin { agent, id, on } => plugin(home, stack, agent, id, *on),
            Self::Refresh { id } => refresh(home, stack, id),
            Self::Entry { key, on } => {
                edit_toml(None, &Codex.settings(home), ["hooks.state", key, "enabled"], Some(json!(on)))
            }
        }
    }
}
