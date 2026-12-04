use serde_json::{Map, Value, json};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

mod check;
mod check_files;
mod check_market;
mod pick;
mod prefs;
mod text;
pub use check::*;
pub use check_files::*;
pub use check_market::*;
pub use pick::*;
pub use prefs::*;
pub use text::*;

#[cfg(test)]
mod tests;

pub struct Stack {
    pub root: PathBuf,
    pub market: Value,
}

pub fn mode_names(stack: &Path) -> Result<Vec<String>, String> {
    let mut names = BTreeSet::new();
    for role in fs::read_dir(stack.join("roles"))
        .map_err(|e| format!("cannot read roles: {e}"))?
        .flatten()
    {
        let Ok(configs) = fs::read_dir(role.path().join("config")) else {
            continue;
        };
        for config in configs.flatten() {
            let path = config.path();
            if let Some(stem) = path
                .file_stem()
                .filter(|_| path.extension().is_some_and(|x| x == "toml"))
            {
                names.insert(stem.to_string_lossy().into_owned());
            }
        }
    }
    Ok(names.into_iter().collect())
}

pub fn names_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| !n.starts_with('.'))
        .collect();
    names.sort();
    names
}

pub fn read_json(path: &Path) -> Result<Value, String> {
    let text =
        fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{} is not valid JSON: {e}", path.display()))
}

pub fn toml_json(path: &Path) -> Result<Value, String> {
    let text =
        fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let value: toml::Value =
        toml::from_str(&text).map_err(|e| format!("{} is not valid TOML: {e}", path.display()))?;
    serde_json::to_value(value).map_err(|e| e.to_string())
}

pub fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect()
}

impl Stack {
    pub fn load(root: &Path) -> Result<Stack, String> {
        let market =
            read_json(&root.join(".claude-plugin/marketplace.json")).unwrap_or(Value::Null);
        Ok(Stack {
            root: root.to_path_buf(),
            market,
        })
    }

    pub fn plugins(&self) -> Vec<&Map<String, Value>> {
        self.market["plugins"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_object)
            .collect()
    }

    pub fn roles(&self) -> Vec<String> {
        names_in(&self.root.join("roles"))
    }

    pub fn tools(&self) -> Vec<String> {
        names_in(&self.root.join("tools"))
    }

    pub fn config_of(&self, name: &str) -> Option<PathBuf> {
        self.roles()
            .into_iter()
            .map(|role| {
                self.root
                    .join("roles")
                    .join(role)
                    .join("config")
                    .join(format!("{name}.toml"))
            })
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

    pub fn role_plugin(&self, role: &str) -> Option<String> {
        let source = format!("./roles/{role}");
        self.plugins()
            .into_iter()
            .find(|p| p.get("source").and_then(Value::as_str) == Some(source.as_str()))
            .and_then(|p| p.get("name").and_then(Value::as_str).map(str::to_string))
    }

    pub fn expand(
        &self,
        name: &str,
        chain: &[String],
        out: &mut Vec<String>,
    ) -> Result<(), String> {
        if chain.iter().any(|c| c == name) {
            return Err(format!(
                "inherit makes a loop: {} -> {name}",
                chain.join(" -> ")
            ));
        }
        let mut chain = chain.to_vec();
        chain.push(name.to_string());
        let file = self
            .config_of(name)
            .ok_or_else(|| format!("no config named {name} in roles/*/config"))?;
        let role = Stack::role_of(&file);
        if name != role {
            self.expand(&role, &chain, out)?;
        } else if role != "core"
            && let Some(plugin) = self.role_plugin(&role)
        {
            out.push(plugin);
        }
        let inherit = toml_json(&file)
            .map(|v| strings(&v["inherit"]))
            .unwrap_or_default();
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
        Ok(list
            .into_iter()
            .filter(|p| !p.is_empty() && *p != core && seen.insert(p.clone()))
            .collect())
    }

    pub fn want_deps(&self) -> Result<Value, String> {
        let mut out = Map::new();
        for role in self.roles() {
            if role == "core"
                || !self
                    .root
                    .join(format!("roles/{role}/config/{role}.toml"))
                    .is_file()
            {
                continue;
            }
            let Some(plugin) = self.role_plugin(&role) else {
                continue;
            };
            let deps: Vec<Value> = self
                .mode_plugins(&role)?
                .into_iter()
                .filter(|d| *d != plugin)
                .map(Value::String)
                .collect();
            out.insert(plugin, Value::Array(deps));
        }
        Ok(Value::Object(out))
    }

    pub fn role_tools(&self, roles: &[String]) -> Vec<String> {
        let tools: BTreeSet<String> = self
            .plugins()
            .into_iter()
            .filter(|p| {
                p.get("source")
                    .and_then(Value::as_str)
                    .is_some_and(|s| s.starts_with("./tools/"))
            })
            .filter_map(|p| p.get("name").and_then(Value::as_str).map(str::to_string))
            .collect();
        let mut found = BTreeSet::new();
        for p in self.plugins() {
            let Some(rest) = p
                .get("source")
                .and_then(Value::as_str)
                .and_then(|s| s.strip_prefix("./roles/"))
            else {
                continue;
            };
            if !roles.iter().any(|r| r == rest) {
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

    pub fn skills_in(&self, kind: &str, names: &[String]) -> Vec<PathBuf> {
        let mut out = Vec::new();
        for name in names {
            let dir = self.root.join(kind).join(name).join("skills");
            for skill in names_in(&dir) {
                let path = dir.join(&skill);
                if path.join("SKILL.md").is_file() {
                    out.push(path);
                }
            }
        }
        out
    }

    pub fn role_skills(&self, roles: &[String]) -> Vec<PathBuf> {
        let mut out = self.skills_in("roles", roles);
        out.extend(self.skills_in("tools", &self.role_tools(roles)));
        out
    }

    pub fn all_skills(&self) -> Vec<PathBuf> {
        let mut all: BTreeSet<PathBuf> = self.role_skills(&self.roles()).into_iter().collect();
        all.extend(self.skills_in("tools", &self.tools()));
        all.into_iter().collect()
    }

    pub fn short(&self, path: &Path) -> String {
        if let Ok(rest) = path.strip_prefix(&self.root) {
            return rest.display().to_string();
        }
        crate::setup::short(path)
    }

    pub fn summary(&self) -> Value {
        json!({ "roles": self.roles(), "tools": self.tools() })
    }
}
