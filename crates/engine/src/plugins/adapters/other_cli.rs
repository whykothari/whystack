use super::*;
use whystack_providers::plugins::{
    agy_plugins, can_be, cli_entries, manifest_name, market, plugin_on, read_agent, run, unreadable_error,
};
use whystack_stack::find_stack::short;

pub struct OtherCli {
    id: &'static str,
    from_market: bool,
}

pub static ANTIGRAVITY: OtherCli = OtherCli { id: "antigravity", from_market: false };
pub static COPILOT: OtherCli = OtherCli { id: "copilot", from_market: true };
pub static VSCODE: OtherCli = OtherCli { id: "vscode", from_market: true };

fn source_of(tool: &str) -> Result<PathBuf, String> {
    market()?.dirs.remove(tool).ok_or_else(|| format!("the marketplace has no folder for {tool}"))
}

pub fn clear_agy(file: &Path, text: &str, name: &str, source: &str) -> Result<String, String> {
    let text = edit_lists::drop(file, text, &["exclude"], |v| v == name)?;
    edit_lists::drop(file, &text, &["entries"], |v| *v == json!({ "path": source }))
}

impl OtherCli {
    fn name<'a>(&self, id: &'a str) -> &'a str {
        if self.from_market { id } else { tool_of(id) }
    }

    fn set_agy(&self, home: &Path, dir: &Path, name: &str, on: Option<bool>) -> Result<(), String> {
        let file = self.project_file(dir);
        let source = source_of(name);
        let path = source.as_deref().map(short).unwrap_or_default();
        edit_lists::save(Some(dir), &file, &format!("cleared the project setting of {name}"), |text| {
            clear_agy(&file, text, name, &path)
        })?;
        let Some(on) = on.filter(|on| plugin_on(self.id, home, dir, name) != Ok(*on)) else { return Ok(()) };
        if !on {
            return edit_lists::save(Some(dir), &file, &format!("turned off {name}"), |text| {
                edit_lists::add(&file, text, &["exclude"], json!(name))
            });
        }
        let (mut here, unreadable) = cli_entries(self.id, home).ok_or("cannot read the plugins of Antigravity")?;
        here.extend(agy_plugins(home, home, false));
        if here.iter().any(|p| p.id == name) {
            return Err(format!("{name} is off in Antigravity on this computer, so a project cannot turn it on"));
        }
        if unreadable.iter().any(|entry| can_be(entry, name)) {
            return Err(unreadable_error(self.id, name));
        }
        if manifest_name(&source?, true).as_deref() != Some(name) {
            return Err(format!("{name} has no plugin.json that Antigravity reads"));
        }
        edit_lists::save(Some(dir), &file, &format!("turned on {name}"), |text| {
            edit_lists::add(&file, text, &["entries"], json!({ "path": path }))
        })
    }
}

impl PluginAdapter for OtherCli {
    fn id(&self) -> &'static str {
        self.id
    }

    fn read(&self, home: &Path, m: &Market, repo: &Path) -> Agent {
        read_agent(self.id, home, m, repo)
    }

    fn add(&self, home: &Path, id: &str) -> Result<(), String> {
        if self.from_market {
            run_noted(self.id, home, &["plugin", "install", id])?;
            return self.set_every(home, id, false);
        }
        run_noted(self.id, home, &["plugin", "install", &source_of(tool_of(id))?.to_string_lossy()])
    }

    fn remove(&self, home: &Path, id: &str) -> Result<(), String> {
        run_noted(self.id, home, &["plugin", "uninstall", self.name(id)])
    }

    fn set_every(&self, home: &Path, id: &str, on: bool) -> Result<(), String> {
        run(self.id, home, &["plugin", if on { "enable" } else { "disable" }, self.name(id)])
    }

    fn needs_home(&self) -> bool {
        self.from_market
    }

    fn project_file(&self, dir: &Path) -> PathBuf {
        dir.join(if self.from_market { ".github/copilot/settings.local.json" } else { ".agents/plugins.json" })
    }

    fn set_project(&self, home: &Path, dir: &Path, id: &str, on: Option<bool>) -> Result<(), String> {
        if !self.from_market {
            return self.set_agy(home, dir, tool_of(id), on);
        }
        let note = format!("changed the project setting of {id}");
        claude::edit_map(dir, &self.project_file(dir), "enabledPlugins", &note, |plugins| match on {
            Some(on) => drop(plugins.insert(id.to_string(), json!(on))),
            None => drop(plugins.shift_remove(id)),
        })
    }

    fn set_skills(&self, home: &Path, dir: &Path, names: &[&str], on: bool) -> Result<(), String> {
        project_lists::set_skills(self.id, home, dir, names, on)
    }
}
