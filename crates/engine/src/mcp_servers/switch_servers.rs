use super::adapters::{self, Toggle};
use super::*;
use whystack_providers::mcp_servers::sync::*;
use whystack_stack::find_stack::home;

pub fn toggle_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let dir = value["dir"].as_str().ok_or("dir is missing")?;
    let agent = value["agent"].as_str().ok_or("agent is missing")?.to_string();
    let name = value["name"].as_str().ok_or("name is missing")?.to_string();
    let on = value["on"].as_bool().ok_or("on is missing")?;
    let adapter =
        adapters::find(&agent).ok_or_else(|| format!("the page cannot turn servers on and off in {agent}"))?;
    whystack_providers::agents::connected_agents::require(&agent)?;
    if dir != "~" {
        let root = whystack_projects::workspace::allowed(dir)?;
        let home = home().ok_or("cannot find your home folder")?;
        if root == home {
            return Err("pick a project".into());
        }
        let listed = whystack_providers::mcp_servers::list(&agent, &root)?.unwrap_or_default();
        if !listed.iter().any(|(n, _)| n == &name) {
            return Err(format!("{agent} does not list {name} in this project"));
        }
        let _lock = TOGGLE.lock().unwrap_or_else(|p| p.into_inner());
        adapter.project(&home, &root, &name, on)?;
        return Ok(json!({"ok": true}).to_string());
    }
    let listed = SWITCHES
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .as_ref()
        .is_some_and(|s| s.contains(&(agent.clone(), name.clone())));
    if name.starts_with('-') || !listed {
        return Err(format!("{agent} has no switch for {name} here; check again first"));
    }
    let home = home().ok_or("cannot find your home folder")?;
    let _lock = TOGGLE.lock().unwrap_or_else(|p| p.into_inner());
    set_keychain_save_failed(false);
    let all = catalog()?;
    let live = own(&agent, &home);
    let mine = live.get(&name).and_then(Value::as_object);
    adapter.toggle(Toggle { home: &home, name: &name, all, mine }, on)?;
    Ok(json!({ "ok": true }).to_string())
}
