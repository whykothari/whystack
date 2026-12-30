mod adapters;
pub mod agent_look;
pub mod from_mac;
pub mod project_items;

use crate::registries::{BUILT_IN, MARKETPLACES, built_in, install_starter, stage};
use adapters::empty_files::EMPTY;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use whystack_base::run_program::{self, Spec};
use whystack_stack::find_stack;
use whystack_stack::registry::{HOOKS, PLUGINS, SKILLS, STYLES};
use whystack_stack::stack_files::{names_in, read_json, toml_json};
use whystack_stack::{Stack, registry, roles};

fn git(dir: &Path, args: &[&str]) -> Result<(), String> {
    let out = run_program::run(Spec::new("git").args(args).current_dir(dir).limit(find_stack::CLI_LIMIT).with_stderr())
        .map_err(|e| format!("cannot run git: {e}"))?;
    if out.ok { Ok(()) } else { Err(format!("git {} failed: {}", args[0], out.stderr.trim())) }
}

pub fn own_history(dir: &Path) -> Result<(), String> {
    let old = dir.join(".git");
    if old.is_dir() {
        fs::remove_dir_all(&old).map_err(|e| format!("cannot remove {}: {e}", old.display()))?;
    }
    git(dir, &["init", "--quiet", "--initial-branch=main"])?;
    git(dir, &["add", "--all"])?;
    let who = ["-c", "user.name=whystack", "-c", "user.email=whystack@example.com", "-c", "commit.gpgsign=false"];
    git(dir, &[&who[..], &["commit", "--quiet", "--no-verify", "--message", "Start the stack"]].concat())
}

pub fn write_empty(dir: &Path) -> Result<(), String> {
    skeleton(dir, true)
}

fn skeleton(dir: &Path, empty_core: bool) -> Result<(), String> {
    let keeps = [SKILLS, PLUGINS, HOOKS, STYLES, "mods"].map(|d| (format!("{d}/.gitkeep"), ""));
    for (path, text) in EMPTY.map(|(p, t)| (p.to_string(), t)).into_iter().chain(keeps) {
        if !empty_core && path.starts_with("roles/core/") {
            continue;
        }
        let full = dir.join(&path);
        let made = full.parent().map_or(Ok(()), fs::create_dir_all).and_then(|()| fs::write(&full, text));
        made.map_err(|e| format!("cannot write {path}: {e}"))?;
    }
    Ok(())
}

#[derive(Default)]
struct Starter {
    roles: BTreeSet<String>,
    skills: BTreeSet<String>,
    plugins: BTreeSet<String>,
}

impl Starter {
    fn read(shop: &Stack) -> Result<Self, String> {
        let starter = toml_json(&shop.root.join("starter.toml"))?;
        let mut todo: Vec<String> = serde_json::from_value(starter["roles"].clone())
            .map_err(|e| format!("invalid roles in starter.toml: {e}"))?;
        todo.push("core".into());
        let mut items = Self::default();
        while let Some(role) = todo.pop() {
            if !registry::registry_name_ok(&role) {
                return Err(format!("invalid starter role {role}"));
            }
            if !items.roles.insert(role.clone()) {
                continue;
            }
            let dir = shop.root.join("roles").join(&role);
            if !dir.join(&role).join(format!("{role}.toml")).is_file() {
                return Err(format!("missing starter role {role}"));
            }
            for mode in names_in(&dir) {
                let file = dir.join(&mode).join(format!("{mode}.toml"));
                if !file.is_file() {
                    continue;
                }
                let text = fs::read_to_string(file).map_err(|e| format!("cannot read {mode}.toml: {e}"))?;
                items.skills.extend(roles::key_list(&text, "skills")?.0);
                for name in roles::key_list(&text, "inherit")?.0 {
                    if let Some(config) = shop.config_of(&name) {
                        todo.push(Stack::role_of(&config));
                    } else {
                        items.plugins.insert(name);
                    }
                }
            }
        }
        Ok(items)
    }
}

pub fn write_default(dir: &Path) -> Result<(), String> {
    skeleton(dir, false)?;
    let shop = built_in().into_iter().find(|s| s.name == BUILT_IN).ok_or("missing built-in shop")?;
    let copy = stage(&shop.url, None)?;
    let items = Starter::read(&Stack::load(&copy.dir())?)?;
    fs::create_dir(dir.join("roles")).map_err(|e| format!("cannot create roles: {e}"))?;
    let mut markets = [Vec::new(), Vec::new()];
    let wanted: Vec<(&str, String)> = [("roles", items.roles), (SKILLS, items.skills), (PLUGINS, items.plugins)]
        .into_iter()
        .flat_map(|(kind, names)| names.into_iter().map(move |name| (kind, name)))
        .collect();
    for item in install_starter(&copy, dir, &shop, &wanted)? {
        for (list, entries) in markets.iter_mut().zip(item) {
            list.extend(entries);
        }
    }
    for (file, entries) in MARKETPLACES.into_iter().zip(markets) {
        let path = dir.join(file);
        let mut market = read_json(&path)?;
        market["name"] = read_json(&copy.dir().join(file))?["name"].clone();
        market["plugins"] = serde_json::Value::Array(entries);
        fs::write(path, whystack_base::json_paths::pretty(&market)).map_err(|e| format!("cannot write {file}: {e}"))?;
    }
    registry::refresh(&Stack::load(dir)?, &[])?;
    roles::write_deps(dir)?;
    copy.keep(&shop)?;
    Ok(())
}
