use crate::staged_files::{self, Edit};
use super::plugin_switch::edit_toml_locked;
use whystack_providers::mcp_servers::sync::*;
use whystack_providers::plugins::{config_lock, read_config};
use whystack_providers::agents::{find_bin, run_capped_all};
use whystack_base::run_program::Spec;
use whystack_stack::find_stack::home;
use serde_json::{Value, json};
use std::path::Path;

pub fn toggle_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    if value["dir"] != "~" {
        return Err("the page turns servers on and off only for your user".into());
    }
    let agent = value["agent"]
        .as_str()
        .ok_or("agent is missing")?
        .to_string();
    let name = value["name"].as_str().ok_or("name is missing")?.to_string();
    let on = value["on"].as_bool().ok_or("on is missing")?;
    if !AGENTS.contains(&agent.as_str()) {
        return Err(format!(
            "the page cannot turn servers on and off in {agent}"
        ));
    }
    whystack_providers::agents::connected_agents::require(&agent)?;
    let listed = SWITCHES
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .as_ref()
        .is_some_and(|s| s.contains(&(agent.clone(), name.clone())));
    if name.starts_with('-') || !listed {
        return Err(format!(
            "{agent} has no switch for {name} here; check again first"
        ));
    }
    let home = home().ok_or("cannot find your home folder")?;
    let _lock = TOGGLE.lock().unwrap_or_else(|p| p.into_inner());
    set_keychain_save_failed(false);
    let all = catalog()?;
    let live = own(&agent, &home);
    let mine = live.get(&name).and_then(Value::as_object);
    if agent == "codex" {
        if let Some(server) = mine {
            if !on && let Some(why) = off_blocker(&agent, &name, server, None) {
                return Err(format!("The page does not turn {name} off: {why}."));
            }
            codex_enable(&home, &name, on)?;
        } else if on {
            let (server, _) = server_to_add(&agent, &name, &all)?;
            codex_add(&home, &name, &server)?;
        } else {
            return Err(format!("Codex has no server named {name}"));
        }
        return Ok(json!({ "ok": true }).to_string());
    }
    let bin =
        find_bin(&agent).ok_or_else(|| format!("cannot find the {agent} CLI on this computer"))?;
    let mut command = Spec::new(bin);
    command.current_dir(&home);
    let ok = if on {
        let (server, secret) = server_to_add(&agent, &name, &all)?;
        let definition = to_claude(&server)?;
        let json = definition.to_string();
        command.args(["mcp", "add-json", "--scope", "user", &name, "-"]);
        if run_with_input(&mut command, &json)? {
            true
        } else if secret {
            return Err(format!(
                "claude mcp add-json did not take the definition of {name} on stdin. Claude refuses that when whystack ui runs inside a Claude Code session, \
                 and the page never puts its secrets in arguments. Start whystack ui from a terminal, then turn it on again."
            ));
        } else if let Some(why) = argv_risk(&definition) {
            return Err(format!(
                "claude mcp add-json did not take the definition of {name} on stdin, and the page does not put it in arguments, \
                 which other accounts can see, because {why}. Start whystack ui from a terminal, then turn it on again."
            ));
        } else {
            let mut command = Spec::new(find_bin(&agent).ok_or("cannot find the claude CLI")?);
            command
                .current_dir(&home)
                .args(["mcp", "add-json", "--scope", "user", &name, &json]);
            run_capped_all(&mut command, TOGGLE_LIMIT)?.0
        }
    } else {
        let Some(server) = mine else {
            return Err(format!(
                "The page does not turn {name} off: Claude does not keep it in your user settings."
            ));
        };
        let mut all = all;
        let before = all.get(&agent).and_then(|m| m.get(&name)).cloned();
        let copy = Value::Object(redact(&agent, &name, server.clone(), before.as_ref()));
        all.entry(agent.clone())
            .or_insert_with(|| json!({}))
            .as_object_mut()
            .ok_or("the saved copies are not valid")?
            .insert(name.clone(), copy.clone());
        let saved = save_catalog(&all);
        let blocked = off_blocker(&agent, &name, server, saved.then_some(&copy));
        if let Some(why) = blocked {
            return Err(format!("The page does not turn {name} off: {why}."));
        }
        if !keychain_holds(&agent, &name, server) {
            return Err(format!(
                "The page does not turn {name} off: the Keychain does not hold its secrets now, so the page could not turn it on again."
            ));
        }
        command.args(["mcp", "remove", "--scope", "user", &name]);
        run_capped_all(&mut command, TOGGLE_LIMIT)?.0
    };
    if !ok {
        return Err(format!(
            "claude mcp {} {name} failed",
            if on { "add-json" } else { "remove" }
        ));
    }
    Ok(json!({ "ok": true }).to_string())
}

pub fn codex_enable(home: &Path, name: &str, on: bool) -> Result<(), String> {
    let path = codex_config(home);
    let _lock = config_lock();
    let text = read_config(&path)?;
    let parsed: toml::Table = toml::from_str(&text)
        .map_err(|e| format!("~/.codex/config.toml is not valid TOML: {e}"))?;
    let has = parsed
        .get("mcp_servers")
        .and_then(|t| t.get(name))
        .is_some_and(toml::Value::is_table);
    if !has {
        return Err(format!(
            "Codex keeps {name} outside ~/.codex/config.toml, so the page cannot change it"
        ));
    }
    let value = (!on).then_some(json!(false));
    edit_toml_locked(None, &path, "mcp_servers", name, "enabled", value)
}

pub fn codex_add(home: &Path, name: &str, server: &Server) -> Result<(), String> {
    let path = codex_config(home);
    let table = codex_table(name, server)?;
    let _lock = config_lock();
    let old = read_config(&path)?;
    let mut new = old.trim_end().to_string();
    if !new.is_empty() {
        new.push_str("\n\n");
    }
    new.push_str(&table);
    let parsed: toml::Table = toml::from_str(&new)
        .map_err(|e| format!("the new table would break ~/.codex/config.toml: {e}"))?;
    if !parsed
        .get("mcp_servers")
        .and_then(|t| t.get(name))
        .is_some_and(toml::Value::is_table)
    {
        return Err(format!(
            "the page could not add {name} to ~/.codex/config.toml"
        ));
    }
    let note = format!("added the MCP server {name} to Codex");
    staged_files::save(Edit::computer(HISTORY, &note).write(&path, &new, 0o600))
}

pub const HISTORY: &str = "server_history";
