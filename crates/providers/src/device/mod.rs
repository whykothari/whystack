use crate::agents::{AGENTS, adapters::acts, agent_bin, app_path, connected_agents};
use crate::plugins::{claude_home, codex_config, listed_plugins, local_plugins, read_json, read_toml};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use whystack_stack::find_stack::{home, root, short};

mod agent_setup;
mod facts;
mod setup_files;
mod show_file;
mod show_skill;

pub use show_skill::OwnSkill;

#[cfg(test)]
mod tests;

fn installed() -> Vec<Value> {
    AGENTS
        .iter()
        .filter_map(|agent| {
            let (bin, app) = (agent_bin(agent), app_path(agent.apps));
            (bin.is_some() || app.is_some()).then(|| {
                json!({
                    "id": agent.id,
                    "name": agent.name,
                    "company": agent.company,
                    "path": bin.as_deref().map(short),
                    "app": app.as_deref().map(short),
                    "connected": connected_agents::usable(agent.id),
                    "switchesPlugins": crate::plugins::has_project(agent.id),
                })
            })
        })
        .collect()
}

pub fn device_json() -> Result<String, String> {
    let home = home_dir()?;
    let stack = root().ok();
    let mut agents = installed();
    let ids: Vec<&str> =
        AGENTS.iter().map(|a| a.id).filter(|id| agents.iter().any(|agent| agent["id"] == *id)).collect();
    let (facts, plugins) = thread::scope(|scope| {
        let facts = scope.spawn(facts::read);
        let plugins = agent_setup::plugins(&ids, &home, stack.as_deref());
        (facts.join().unwrap_or(Value::Null), plugins)
    });
    let skills = agent_setup::skills(&ids, &home, stack.as_deref());
    let files = setup_files::all(&ids, &home, stack.as_deref());
    for agent in &mut agents {
        let id = agent["id"].as_str().unwrap_or_default().to_string();
        agent["plugins"] = plugins.count(&id);
        agent["skills"] = skills.count(&id);
        agent["instructions"] = files
            .iter()
            .filter(|f| f["agent"] == id && f["kind"] == "instructions")
            .map(|f| f["path"].clone())
            .collect();
    }
    Ok(json!({
        "facts": facts,
        "agents": agents,
        "plugins": plugins.rows,
        "skills": skills.rows,
        "files": files,
        "stack": stack.as_deref().map(short),
    })
    .to_string())
}

fn known_ids() -> Vec<&'static str> {
    AGENTS.iter().map(|a| a.id).collect()
}

fn home_dir() -> Result<PathBuf, String> {
    home().ok_or_else(|| "cannot find your home folder".to_string())
}

pub fn file_json(path: &str) -> Result<String, String> {
    let home = home_dir()?;
    show_file::read(&home, &setup_files::all(&known_ids(), &home, root().ok().as_deref()), path)
        .map(|file| file.to_string())
}

pub fn editable_file(path: &str) -> Result<(PathBuf, String), String> {
    let home = home_dir()?;
    show_file::editable(&home, &setup_files::all(&known_ids(), &home, root().ok().as_deref()), path)
}

pub fn skill_json(path: &str) -> Result<String, String> {
    show_skill::read(&known_ids(), &home_dir()?, root().ok().as_deref(), path).map(|skill| skill.to_string())
}

pub fn own_skill(path: &str) -> Result<OwnSkill, String> {
    show_skill::own(&known_ids(), &home_dir()?, root().ok().as_deref(), path)
}

pub fn has_plugin(agent: &str, id: &str) -> Result<bool, String> {
    let found = agent_setup::plugins(&[agent], &home_dir()?, root().ok().as_deref());
    Ok(found.rows.iter().any(|row| row["id"] == id))
}
