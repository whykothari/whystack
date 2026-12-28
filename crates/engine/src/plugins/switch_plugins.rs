use super::adapters;
use super::*;
use crate::staged_files;
use whystack_projects::files::no_link_at;
use whystack_providers::plugins::*;
use whystack_stack::find_stack::{home, root};

pub fn edit_toml(project: Option<&Path>, path: &Path, at: [&str; 3], value: Option<Value>) -> Result<(), String> {
    let _lock = config_lock();
    staged_files::set_toml_key(HISTORY, project, path, at, value)
}

pub fn project_switch_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let on = value["on"].as_bool().ok_or("on is missing")?;
    let dir = resolve(value["dir"].as_str().unwrap_or_default())?.ok_or("pick a project")?;
    let home = home().ok_or("cannot find your home folder")?;
    let strings = |key: &str| value[key].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>();
    let switch = |agent: &str| {
        let adapter = adapters::find(agent).ok_or_else(|| format!("the page cannot change {agent}"))?;
        whystack_providers::agents::connected_agents::require(agent)?;
        no_link_at(&dir, &adapter.project_file(&dir))?;
        let Some(id) = value["plugin"].as_str() else {
            return adapter.set_skills(&home, &dir, &strings("skills"), on);
        };
        adapter.set_project(&home, &dir, id, None)?;
        if plugin_on(agent, &home, &dir, id)? != on {
            adapter.set_project(&home, &dir, id, Some(on))?;
        }
        Ok(())
    };
    let failed: Vec<String> = strings("agents").into_iter().filter_map(|agent| switch(agent).err()).collect();
    if !failed.is_empty() {
        return Err(failed.join(". "));
    }
    Ok(json!({ "ok": true }).to_string())
}

pub fn set_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let agent = value["agent"].as_str().ok_or("agent is missing")?;
    let what = value["what"].as_str().ok_or("what is missing")?;
    let adapter = adapters::find(agent).ok_or_else(|| format!("the page cannot change plugins in {agent}"))?;
    whystack_providers::agents::connected_agents::require(agent)?;
    if what == "trust" {
        if !adapter.has_trust() {
            return Err("only Codex has project trust on this page".into());
        }
        let dir = resolve(value["dir"].as_str().unwrap_or_default())?.ok_or("pick a project to trust")?;
        let home = home().ok_or("cannot find your home folder")?;
        adapter.trust(&home, &dir)?;
        return Ok(json!({ "ok": true }).to_string());
    }
    let tool = value["tool"].as_str().ok_or("tool is missing")?;
    let on = value["on"].as_bool();
    let m = market()?;
    if !m.tools.iter().any(|t| t == tool) {
        return Err(format!("{tool} is not a tool plugin in the marketplace"));
    }
    let home = home().ok_or("cannot find your home folder")?;
    let repo = root()?;
    let id = format!("{tool}@{}", m.name);
    let need_added = || {
        let state = adapter.read(&home, &m, &repo);
        if state.may_have(tool, &m) {
            return Err(unreadable_error(agent, tool));
        }
        let added = state.added.contains(&id);
        added.then_some(()).ok_or_else(|| format!("add {tool} to this computer in {agent} first"))
    };
    match what {
        "mac" => {
            if on.ok_or("on is missing")? {
                crate::versions::settle_now()?;
                ensure_market(agent, &home, &m, &repo, tool)?;
                adapter.add(&home, &id)?;
            } else {
                adapter.remove(&home, &id)?;
            }
        }
        "every" => {
            let on = on.ok_or("on is missing")?;
            need_added()?;
            adapter.set_every(&home, &id, on)?;
        }
        "project" => {
            if !has_project(agent) {
                return Err(project_note(agent).unwrap_or("this agent has no project setting for plugins").into());
            }
            let dir =
                resolve(value["dir"].as_str().unwrap_or_default())?.ok_or("pick a project for a project setting")?;
            no_link_at(&dir, &adapter.project_file(&dir))?;
            if on == Some(true) && adapter.needs_home() {
                need_added()?;
            }
            adapter.set_project(&home, &dir, &id, on)?;
        }
        _ => return Err(format!("unknown setting {what}")),
    }
    Ok(json!({ "ok": true }).to_string())
}
