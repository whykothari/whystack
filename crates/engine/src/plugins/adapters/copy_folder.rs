use super::*;
use crate::staged_files::{self, Edit};
use std::os::unix::fs::PermissionsExt;
use whystack_providers::agents::connected_agents::name_of;
use whystack_providers::plugins::{
    grok_can_enable, grok_plugins, grok_trusted, local_plugins, market, plugin_on, project_note, read_agent,
};
use whystack_stack::find_stack::short;

pub struct CopyFolder(&'static str);

pub static CURSOR: CopyFolder = CopyFolder("cursor");
pub static GROK: CopyFolder = CopyFolder("grok");

fn files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    for entry in fs::read_dir(dir).map_err(|e| format!("cannot read {}: {e}", dir.display()))? {
        let path = entry.map_err(|e| e.to_string())?.path();
        let kind = fs::symlink_metadata(&path).map_err(|e| e.to_string())?.file_type();
        if kind.is_dir() {
            files(&path, out)?;
        } else if kind.is_file() {
            out.push(path);
        }
    }
    Ok(())
}

fn grok_config(base: &Path) -> PathBuf {
    base.join(".grok/config.toml")
}

pub fn switch_grok(file: &Path, text: &str, name: &str, on: Option<bool>) -> Result<String, String> {
    let mut text = text.to_string();
    for key in ["enabled", "disabled"] {
        text = edit_lists::drop(file, &text, &["plugins", key], |v| v == name)?;
    }
    match on {
        Some(on) => edit_lists::add(file, &text, &["plugins", if on { "enabled" } else { "disabled" }], json!(name)),
        None => Ok(text),
    }
}

pub fn clear_grok(file: &Path, text: &str, name: &str, source: Option<&str>) -> Result<String, String> {
    let text = edit_lists::drop(file, text, &["plugins", "disabled"], |v| v == name)?;
    edit_lists::drop(file, &text, &["plugins", "paths"], |v| v.as_str().is_some_and(|p| source == Some(p)))
}

fn save_grok(file: &Path, name: &str, on: Option<bool>) -> Result<(), String> {
    edit_lists::save(None, file, &format!("changed {name} in {}", short(file)), |text| {
        switch_grok(file, text, name, on)
    })
}

impl CopyFolder {
    fn root(&self, home: &Path) -> Result<PathBuf, String> {
        local_plugins(self.0, home).ok_or_else(|| format!("{} has no plugin folder", name_of(self.0)))
    }
}

impl PluginAdapter for CopyFolder {
    fn id(&self) -> &'static str {
        self.0
    }

    fn read(&self, home: &Path, m: &Market, repo: &Path) -> Agent {
        read_agent(self.0, home, m, repo)
    }

    fn add(&self, home: &Path, id: &str) -> Result<(), String> {
        let tool = tool_of(id);
        let target = self.root(home)?.join(tool);
        if self.0 == "grok" && grok_plugins(home, None).iter().any(|p| p.id == tool && p.path != target) {
            return Ok(());
        }
        let m = market()?;
        let source = m.dirs.get(tool).ok_or_else(|| format!("the marketplace has no folder for {tool}"))?;
        let mut list = Vec::new();
        files(source, &mut list)?;
        let mut edit = Edit::computer(HISTORY, &format!("added {tool} to {}", name_of(self.0)));
        for file in list {
            let text = fs::read_to_string(&file).map_err(|e| format!("cannot copy {}: {e}", file.display()))?;
            let mode = fs::metadata(&file).map_or(0o644, |m| m.permissions().mode() & 0o777);
            let rel = file.strip_prefix(source).map_err(|e| e.to_string())?;
            edit = edit.write(&target.join(rel), &text, mode);
        }
        staged_files::save(edit)
    }

    fn remove(&self, home: &Path, id: &str) -> Result<(), String> {
        let tool = tool_of(id);
        let root = self.root(home)?;
        let target = root.join(tool);
        if target.is_dir() {
            let mut list = Vec::new();
            files(&target, &mut list)?;
            let mut edit = Edit::computer(HISTORY, &format!("removed {tool} from {}", name_of(self.0)));
            for file in list {
                edit = edit.remove(&file, &root);
            }
            staged_files::save(edit)?;
        }
        if self.0 != "grok" {
            return Ok(());
        }
        let kept = grok_plugins(home, None).iter().any(|p| p.id == tool);
        save_grok(&grok_config(home), tool, if kept { Some(false) } else { None })
    }

    fn set_every(&self, home: &Path, id: &str, on: bool) -> Result<(), String> {
        if self.0 == "grok" {
            return save_grok(&grok_config(home), tool_of(id), Some(on));
        }
        if on { Ok(()) } else { Err(project_note(self.0).unwrap_or_default().to_string()) }
    }

    fn needs_home(&self) -> bool {
        false
    }

    fn project_file(&self, dir: &Path) -> PathBuf {
        dir.join(if self.0 == "grok" { ".grok/config.toml" } else { ".cursor" })
    }

    fn set_project(&self, home: &Path, dir: &Path, id: &str, on: Option<bool>) -> Result<(), String> {
        if self.0 != "grok" {
            return Err(project_note(self.0).unwrap_or_default().to_string());
        }
        let (tool, file) = (tool_of(id), grok_config(dir));
        let source = market()?.dirs.remove(tool).map(|p| short(&p));
        let note = format!("changed the project setting of {tool}");
        edit_lists::save(Some(dir), &file, &note, |text| clear_grok(&file, text, tool, source.as_deref()))?;
        let Some(on) = on.filter(|on| plugin_on(self.0, home, dir, tool) != Ok(*on)) else { return Ok(()) };
        if !on {
            return edit_lists::save(Some(dir), &file, &note, |text| {
                edit_lists::add(&file, text, &["plugins", "disabled"], json!(tool))
            });
        }
        if !grok_trusted(home, dir) {
            return Err("Grok Build does not trust this project. Trust it in Grok Build first".into());
        }
        let source = source
            .filter(|_| grok_can_enable(home, dir, tool))
            .ok_or_else(|| format!("{tool} is off in Grok Build on this computer, so a project cannot turn it on"))?;
        edit_lists::save(Some(dir), &file, &note, |text| {
            edit_lists::add(&file, text, &["plugins", "paths"], json!(source))
        })
    }
}
