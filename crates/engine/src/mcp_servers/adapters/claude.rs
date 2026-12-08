use super::*;
use whystack_base::run_program::Spec;
use whystack_providers::agents::{find_bin, run_capped_all};
use whystack_providers::mcp_servers::sync::*;

pub struct Claude;

fn turn_on(home: &Path, name: &str, all: &Map<String, Value>) -> Result<bool, String> {
    let (server, secret) = server_to_add("claude", name, all)?;
    let definition = to_claude(&server)?;
    let json = definition.to_string();
    let mut command = Spec::new(find_bin("claude").ok_or("cannot find the claude CLI on this computer")?);
    command.current_dir(home).args(["mcp", "add-json", "--scope", "user", name, "-"]);
    if run_with_input(&mut command, &json)? {
        return Ok(true);
    }
    if secret {
        return Err(format!(
            "claude mcp add-json did not take the definition of {name} on stdin. Claude refuses that when whystack ui runs inside a Claude Code session, \
             and the page never puts its secrets in arguments. Start whystack ui from a terminal, then turn it on again."
        ));
    }
    if let Some(why) = argv_risk(&definition) {
        return Err(format!(
            "claude mcp add-json did not take the definition of {name} on stdin, and the page does not put it in arguments, \
             which other accounts can see, because {why}. Start whystack ui from a terminal, then turn it on again."
        ));
    }
    let mut command = Spec::new(find_bin("claude").ok_or("cannot find the claude CLI")?);
    command.current_dir(home).args(["mcp", "add-json", "--scope", "user", name, &json]);
    Ok(run_capped_all(&mut command, TOGGLE_LIMIT)?.0)
}

fn turn_off(job: Toggle) -> Result<bool, String> {
    let name = job.name;
    let Some(server) = job.mine else {
        return Err(format!("The page does not turn {name} off: Claude does not keep it in your user settings."));
    };
    let mut all = job.all;
    let before = all.get("claude").and_then(|m| m.get(name)).cloned();
    let copy = Value::Object(redact("claude", name, server.clone(), before.as_ref()));
    all.entry("claude")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or("the saved copies are not valid")?
        .insert(name.to_string(), copy.clone());
    let saved = save_catalog(&all);
    if let Some(why) = off_blocker("claude", name, server, saved.then_some(&copy)) {
        return Err(format!("The page does not turn {name} off: {why}."));
    }
    if !keychain_holds("claude", name, server) {
        return Err(format!(
            "The page does not turn {name} off: the Keychain does not hold its secrets now, so the page could not turn it on again."
        ));
    }
    let mut command = Spec::new(find_bin("claude").ok_or("cannot find the claude CLI on this computer")?);
    command.current_dir(job.home).args(["mcp", "remove", "--scope", "user", name]);
    Ok(run_capped_all(&mut command, TOGGLE_LIMIT)?.0)
}

impl ServerAdapter for Claude {
    fn id(&self) -> &'static str {
        "claude"
    }

    fn toggle(&self, job: Toggle, on: bool) -> Result<(), String> {
        let name = job.name;
        let ok = if on { turn_on(job.home, name, &job.all)? } else { turn_off(job)? };
        if !ok {
            return Err(format!("claude mcp {} {name} failed", if on { "add-json" } else { "remove" }));
        }
        Ok(())
    }
}
