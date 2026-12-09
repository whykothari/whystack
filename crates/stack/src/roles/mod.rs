mod dependencies;
mod merge_configs;
mod new_role;

pub use dependencies::*;
pub use merge_configs::*;
pub use new_role::*;

use crate::Stack;
use crate::check_all::Report;
use crate::stack_files::{names_in, strings, toml_json};
use crate::find_stack::stack;
use crate::text_checks::{matching, simple_name};
use serde_json::{Map, Value};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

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

impl Stack {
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
}

pub const RESERVED_MODES: [&str; 1] = ["none"];

pub fn mode_name_free(name: &str) -> Result<(), String> {
    if RESERVED_MODES.contains(&name) {
        return Err(format!(
            "{name} is a word of whystack mode, so a mode cannot have that name"
        ));
    }
    let root = stack()?;
    if crate::Stack::load(&root)?.plugins().iter().any(|p| p["name"] == name) {
        return Err(format!("a plugin named {name} already exists"));
    }
    let roles = root.join("roles");
    for entry in fs::read_dir(&roles).into_iter().flatten().flatten() {
        let role = entry.file_name().to_string_lossy().into_owned();
        if role == name {
            return Err(format!("a role named {name} already exists"));
        }
        if entry
            .path()
            .join("config")
            .join(format!("{name}.toml"))
            .exists()
        {
            return Err(format!("the role {role} already has a mode named {name}"));
        }
    }
    Ok(())
}

pub type Inherit = (Vec<String>, Option<(usize, usize)>);

pub fn inherit_list(text: &str) -> Result<Inherit, String> {
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if trimmed.starts_with('[') {
            break;
        }
        if let Some(rest) = trimmed.strip_prefix("inherit")
            && rest.trim_start().starts_with('=')
        {
            let open = at + line.find('[').ok_or("inherit is not a list")?;
            let close = matching(text, open).ok_or("the inherit list has no end")?;
            let bad = || "inherit must be a list of names".to_string();
            let table: toml::Table =
                toml::from_str(&format!("inherit = {}\n", &text[open..=close]))
                    .map_err(|_| bad())?;
            let items = table["inherit"]
                .as_array()
                .ok_or_else(bad)?
                .iter()
                .map(|v| v.as_str().map(str::to_string).ok_or_else(bad))
                .collect::<Result<Vec<_>, _>>()?;
            return Ok((items, Some((open, close + 1))));
        }
        at += line.len();
    }
    Ok((Vec::new(), None))
}

pub(crate) fn check_configs(r: &mut Report) {
    for role in r.stack.roles().into_iter().filter(|r| r != "core") {
        let dir = r.stack.root.join(format!("roles/{role}/config"));
        let own = dir.join(format!("{role}.toml"));
        if !own.is_file() {
            r.fail(&own, format!("role {role} has no config/{role}.toml"));
        }
        for name in names_in(&dir).into_iter().filter(|n| n.ends_with(".toml")) {
            let cfg = name.trim_end_matches(".toml").to_string();
            if !r
                .stack
                .root
                .join(format!("roles/{role}/skills/{cfg}"))
                .is_dir()
            {
                r.fail(&dir.join(&name), format!("no skill {cfg} in role {role}"));
            }
        }
    }
}

fn list(picked: &Value, key: &str) -> Vec<String> {
    match picked.get(key) {
        None => Vec::new(),
        Some(Value::Array(items)) if items.iter().all(Value::is_string) => strings(&picked[key]),
        Some(_) => vec!["(not a list of names)".to_string()],
    }
}

fn is_plugin_ref(text: &str) -> bool {
    let ok = |s: &str| simple_name(s, "._-");
    text.split_once('@').is_some_and(|(a, b)| ok(a) && ok(b))
}

pub fn check_picks(r: &mut Report) {
    let core_servers: Vec<String> = r
        .stack
        .role_mcp("core", Some(&[]))
        .ok()
        .and_then(|v| v.as_object().map(|m| m.keys().cloned().collect()))
        .unwrap_or_default();
    for role in r.stack.roles().into_iter().filter(|r| r != "core") {
        let own = r
            .stack
            .root
            .join(format!("roles/{role}/config/{role}.toml"));
        if !own.is_file() {
            continue;
        }
        let offer = toml_json(&own)
            .map(|v| strings(&v["plugins"]))
            .unwrap_or_default();
        let dir = r.stack.root.join(format!("roles/{role}/config"));
        for name in names_in(&dir).into_iter().filter(|n| n.ends_with(".toml")) {
            let file = dir.join(&name);
            let Ok(picked) = toml_json(&file) else {
                r.fail(&file, "is not valid TOML");
                continue;
            };
            let mut bad = Vec::new();
            if picked.get("tools").is_some() {
                bad.push(
                    "tools (gone: a mode gets each tool in inherit, as the role plugin needs them)"
                        .to_string(),
                );
            }
            for s in list(&picked, "mcp")
                .into_iter()
                .filter(|s| !core_servers.contains(s))
            {
                bad.push(format!("MCP server {s} (mcp picks core servers only)"));
            }
            let plugins = list(&picked, "plugins");
            if file == own {
                for p in plugins.into_iter().filter(|p| !is_plugin_ref(p)) {
                    bad.push(format!("plugin {p} (use name@marketplace)"));
                }
            } else {
                for p in plugins.into_iter().filter(|p| !offer.contains(p)) {
                    bad.push(format!("plugin {p}"));
                }
            }
            if !bad.is_empty() {
                r.fail(
                    &file,
                    format!(
                        "picks names that role {role} does not offer: {}",
                        bad.join(", ")
                    ),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_an_inherit_list_as_toml() {
        let text = "inherit = [\n  'core', # a # note\n  \"a#b\",\n]\n[x]\ninherit = [\"no\"]\n";
        let (items, span) = inherit_list(text).unwrap();
        assert_eq!(items, ["core", "a#b"]);
        let (open, end) = span.unwrap();
        assert_eq!(&text[open..end], "[\n  'core', # a # note\n  \"a#b\",\n]");
        assert!(inherit_list("inherit = [1]\n").is_err());
        assert_eq!(inherit_list("[x]\n").unwrap().0, Vec::<String>::new());
    }

    #[test]
    fn refuses_the_name_none_for_a_mode() {
        assert!(mode_name_free("none").is_err());
    }
}
