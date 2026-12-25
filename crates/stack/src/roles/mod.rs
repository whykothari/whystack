mod check_modes;
mod dependencies;
mod merge_configs;
mod mode_lists;
mod new_mode;
mod new_mode_files;
mod new_plugin;
mod new_servers;

pub use check_modes::*;
pub use dependencies::*;
pub use merge_configs::*;
pub use mode_lists::*;
pub use new_mode::*;
pub use new_mode_files::*;
pub use new_plugin::*;
pub use new_servers::*;

use crate::Stack;
use crate::find_stack::stack;
use crate::stack_files::{strings, toml_json};
use serde_json::{Map, Value};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

pub fn mode_names(stack: &Path) -> Result<Vec<String>, String> {
    let mut names = BTreeSet::new();
    for role in fs::read_dir(stack.join("roles")).map_err(|e| format!("cannot read roles: {e}"))?.flatten() {
        for mode in fs::read_dir(role.path()).into_iter().flatten().flatten() {
            let name = mode.file_name().to_string_lossy().into_owned();
            if mode.path().join(format!("{name}.toml")).is_file() {
                names.insert(name);
            }
        }
    }
    Ok(names.into_iter().collect())
}

impl Stack {
    pub fn config_of(&self, name: &str) -> Option<PathBuf> {
        if !crate::registry::safe(name) {
            return None;
        }
        self.roles()
            .into_iter()
            .map(|role| self.root.join("roles").join(role).join(name).join(format!("{name}.toml")))
            .find(|p| p.is_file())
    }

    pub fn role_of(config: &Path) -> String {
        config
            .parent()
            .and_then(Path::parent)
            .and_then(Path::file_name)
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    pub fn role_plugin(&self, mode: &str) -> Option<String> {
        let dir = self.config_of(mode)?;
        let dir = dir.parent()?.strip_prefix(&self.root).ok()?;
        let source = format!("./{}", dir.display());
        self.plugins()
            .into_iter()
            .find(|p| p.get("source").and_then(Value::as_str) == Some(source.as_str()))
            .and_then(|p| p.get("name").and_then(Value::as_str).map(str::to_string))
    }

    pub fn expand(&self, name: &str, chain: &[String], out: &mut Vec<String>) -> Result<(), String> {
        if chain.iter().any(|c| c == name) {
            return Err(format!("inherit makes a loop: {} -> {name}", chain.join(" -> ")));
        }
        let mut chain = chain.to_vec();
        chain.push(name.to_string());
        let file = self.config_of(name).ok_or_else(|| format!("no mode named {name} in roles/*/{name}/{name}.toml"))?;
        if name != "core"
            && let Some(plugin) = self.role_plugin(name)
        {
            out.push(plugin);
        }
        let inherit = toml_json(&file).map(|v| strings(&v["inherit"])).unwrap_or_default();
        for entry in inherit {
            if self.config_of(&entry).is_some() {
                self.expand(&entry, &chain, out)?;
            } else {
                out.push(entry);
            }
        }
        Ok(())
    }

    pub fn mode_plugins(&self, name: &str) -> Result<Vec<String>, String> {
        let mut list = Vec::new();
        self.expand(name, &[], &mut list)?;
        let core = self.role_plugin("core").unwrap_or_default();
        let mut seen = BTreeSet::new();
        Ok(list.into_iter().filter(|p| !p.is_empty() && *p != core && seen.insert(p.clone())).collect())
    }

    pub fn want_deps(&self) -> Result<Value, String> {
        let mut out = Map::new();
        for mode in mode_names(&self.root)?.into_iter().filter(|m| m != "core") {
            let Some(plugin) = self.role_plugin(&mode) else {
                continue;
            };
            let deps: Vec<Value> =
                self.mode_plugins(&mode)?.into_iter().filter(|d| *d != plugin).map(Value::String).collect();
            out.insert(plugin, Value::Array(deps));
        }
        Ok(Value::Object(out))
    }

    pub fn role_tools(&self, modes: &[String]) -> Vec<String> {
        let tools: BTreeSet<String> = self
            .plugins()
            .into_iter()
            .filter(|p| {
                p.get("source")
                    .and_then(Value::as_str)
                    .is_some_and(|s| s.starts_with(&format!("./{}/", crate::registry::PLUGINS)))
            })
            .filter_map(|p| p.get("name").and_then(Value::as_str).map(str::to_string))
            .collect();
        let names: Vec<String> = modes.iter().filter_map(|m| self.role_plugin(m)).collect();
        let mut found = BTreeSet::new();
        for p in self.plugins() {
            let is_role = p.get("source").and_then(Value::as_str).is_some_and(|s| s.starts_with("./roles/"));
            if !is_role || !p.get("name").and_then(Value::as_str).is_some_and(|n| names.iter().any(|m| m == n)) {
                continue;
            }
            for dep in strings(p.get("dependencies").unwrap_or(&Value::Null)) {
                if tools.contains(&dep) {
                    found.insert(dep);
                }
            }
        }
        found.into_iter().collect()
    }
}

pub const RESERVED_MODES: [&str; 1] = ["none"];

pub fn mode_name_free(name: &str) -> Result<(), String> {
    mode_name_free_in(&stack()?, name)
}

pub fn mode_name_free_in(root: &Path, name: &str) -> Result<(), String> {
    if RESERVED_MODES.contains(&name) {
        return Err(format!("{name} is a word of whystack mode, so a mode cannot have that name"));
    }
    if crate::plugins::plugin_folder(root, name).is_some()
        || crate::Stack::load(root)?.plugins().iter().any(|p| p["name"] == name)
    {
        return Err(format!("a plugin named {name} already exists"));
    }
    let roles = root.join("roles");
    for entry in fs::read_dir(&roles).into_iter().flatten().flatten() {
        let role = entry.file_name().to_string_lossy().into_owned();
        if role == name {
            return Err(format!("a role named {name} already exists"));
        }
        if entry.path().join(name).exists() {
            return Err(format!("the role {role} already has a mode named {name}"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_an_inherit_list_as_toml() {
        let text = "inherit = [\n  'core', # a # note\n  \"a#b\",\n]\n[x]\ninherit = [\"no\"]\n";
        let (items, span) = key_list(text, "inherit").unwrap();
        assert_eq!(items, ["core", "a#b"]);
        let (open, end) = span.unwrap();
        assert_eq!(&text[open..end], "[\n  'core', # a # note\n  \"a#b\",\n]");
        assert!(key_list("inherit = [1]\n", "inherit").is_err());
        assert_eq!(key_list("[x]\n", "inherit").unwrap().0, Vec::<String>::new());
    }

    #[test]
    fn refuses_the_name_none_for_a_mode() {
        let refused = mode_name_free_in(Path::new("/no-stack"), "none").unwrap_err();
        assert!(refused.contains("a word of whystack mode"), "{refused}");
    }
}
