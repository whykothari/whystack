use super::config_edits::{Change, change, list_name};
use super::*;
use staged_files::Edit;
use whystack_providers::mcp_servers::adapters as configs;

pub struct Files(pub &'static str);

fn unlisted(path: &Path, text: String, key: &str, name: &str) -> Result<String, String> {
    Ok(list_name(path, &text, key, name, false)?.unwrap_or(text))
}

impl Files {
    fn listed(&self, edit: Edit, home: &Path, name: &str, off: bool) -> Result<Edit, String> {
        let (path, key) = match self.0 {
            "copilot" => (home.join(configs::COPILOT_HOME), configs::COPILOT_OFF),
            _ => (configs::config_path(self.0, home, false)?, configs::GROK_OFF),
        };
        let (text, _) = configs::document(&path)?;
        Ok(match list_name(&path, &text, key, name, off)? {
            Some(text) => edit.write(&path, &text, 0o600),
            None => edit,
        })
    }

    fn change_home(&self, edit: Edit, home: &Path, name: &str, what: Change) -> Result<Edit, String> {
        let path = configs::config_path(self.0, home, false)?;
        let (mut text, _) = configs::document(&path)?;
        if self.0 == "grok" && !matches!(what, Change::On(false)) {
            text = unlisted(&path, text, configs::GROK_OFF, name)?;
        }
        Ok(edit.write(&path, &change(self.0, &path, &text, name, what)?, 0o600))
    }

    fn add(&self, edit: Edit, job: &Toggle) -> Result<Edit, String> {
        let (server, _) = server_to_add(self.0, job.name, &job.all)?;
        let entry = configs::to_file(self.0, &server)?;
        let edit = self.change_home(edit, job.home, job.name, Change::Put(&entry))?;
        if self.0 == "copilot" { self.listed(edit, job.home, job.name, false) } else { Ok(edit) }
    }

    fn set(&self, edit: Edit, home: &Path, name: &str, on: bool) -> Result<Edit, String> {
        if self.0 == "copilot" {
            return self.listed(edit, home, name, !on);
        }
        self.change_home(edit, home, name, Change::On(on))
    }

    fn remove(&self, edit: Edit, job: Toggle, server: &Server) -> Result<Edit, String> {
        keep_copy(self.0, job.name, server, job.all)?;
        self.change_home(edit, job.home, job.name, Change::Remove)
    }

    fn project_text(&self, home: &Path, path: &Path, name: &str, on: bool) -> Result<Option<String>, String> {
        let agent = self.0;
        let (text, value) = configs::document(path)?;
        let entries = configs::entries(agent, &value)?;
        let mine = entries.get(name);
        let home_off = configs::settings(agent, home, false)?.get(name).is_some_and(|s| s["enabled"] == false);
        let off = configs::off_entry(agent);
        let change = |text: &str, what| change(agent, path, text, name, what).map(Some);
        let covers = mine == Some(&off);
        if on && home_off && configs::home_off_wins(agent) && (covers || mine.is_none()) {
            return Err(format!("{name} is off on this computer. Turn it on there first."));
        }
        match (mine, on) {
            (None, true) if home_off => change(&text, Change::Put(&json!({ "enabled": true }))),
            (None, true) => Ok(None),
            (None, false) => change(&text, Change::Put(&off)),
            (Some(_), false) if covers => Ok(None),
            (Some(_), true) if covers => {
                let bare = change(&text, Change::Remove)?.unwrap_or_default();
                if home_off { change(&bare, Change::Put(&json!({ "enabled": true }))) } else { Ok(Some(bare)) }
            }
            (Some(entry), false) if home_off && *entry == json!({ "enabled": true }) => change(&text, Change::Remove),
            (Some(_), on) => change(&text, Change::On(on)),
        }
    }

    fn project_edit(&self, home: &Path, dir: &Path, name: &str, on: bool) -> Result<Option<Edit>, String> {
        if configs::removes_entry(self.0) {
            return Err(configs::NO_PROJECT_SWITCH.into());
        }
        if let Some(why) = configs::trust_blocker(self.0, home, dir) {
            return Err(why);
        }
        configs::write_blocker(self.0, dir, true)?;
        let (path, text) = if self.0 == "copilot" {
            let path = dir.join(configs::COPILOT_LOCAL);
            let text = list_name(&path, &configs::document(&path)?.0, configs::COPILOT_OFF, name, !on)?;
            (path, text)
        } else {
            let path = configs::config_path(self.0, dir, true)?;
            let text = self.project_text(home, &path, name, on)?;
            (path, text)
        };
        let Some(text) = text else { return Ok(None) };
        let edit = Edit::project(HISTORY, dir, &note(name, on));
        Ok(Some(match without_empty(self.0, &path, &text)? {
            Some(text) => edit.write(&path, &text, 0o644),
            None => edit.remove(&path, dir),
        }))
    }

    fn home_edit(&self, job: Toggle, on: bool) -> Result<Option<Edit>, String> {
        let (agent, home, name) = (self.0, job.home, job.name);
        configs::write_blocker(agent, home, false)?;
        let edit = Edit::computer(HISTORY, &note(name, on));
        let edit = match job.mine {
            Some(_) if on && configs::removes_entry(agent) => return Ok(None),
            Some(server) if configs::removes_entry(agent) => self.remove(edit, job, server)?,
            Some(server) => {
                if !on && let Some(why) = off_blocker(agent, name, server, None) {
                    return Err(format!("The page does not turn {name} off: {}.", why.trim_end_matches('.')));
                }
                self.set(edit, home, name, on)?
            }
            None if agent == "grok" && (!on || configs::inherits(home, name)) => self.listed(edit, home, name, !on)?,
            None if on => self.add(edit, &job)?,
            None => return Err(format!("This agent has no server named {name}")),
        };
        Ok((!edit.files.is_empty()).then_some(edit))
    }
}

fn note(name: &str, on: bool) -> String {
    format!("turned the MCP server {name} {}", if on { "on" } else { "off" })
}

fn without_empty(agent: &str, path: &Path, text: &str) -> Result<Option<String>, String> {
    if whystack_base::config_text::is_toml(path) {
        return Ok((!text.trim().is_empty()).then(|| text.to_string()));
    }
    let mut value: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let keys = configs::server_keys(agent);
    for depth in (1..=keys.len()).rev() {
        let parent = keys[..depth - 1].iter().fold(&mut value, |at, key| &mut at[*key]);
        if let Some(map) = parent.as_object_mut()
            && map.get(keys[depth - 1]).is_some_and(|v| v == &json!({}))
        {
            map.shift_remove(keys[depth - 1]);
        }
    }
    Ok((value != json!({})).then(|| pretty(&value)))
}

impl ServerAdapter for Files {
    fn id(&self) -> &'static str {
        self.0
    }

    fn project(&self, home: &Path, dir: &Path, name: &str, on: bool) -> Result<(), String> {
        self.project_edit(home, dir, name, on)?.map_or(Ok(()), staged_files::save)
    }

    fn toggle(&self, job: Toggle, on: bool) -> Result<(), String> {
        self.home_edit(job, on)?.map_or(Ok(()), staged_files::save)
    }
}

#[cfg(test)]
mod tests;
