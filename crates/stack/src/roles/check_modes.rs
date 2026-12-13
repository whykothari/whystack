use super::mode_names;
use crate::check_all::Report;
use crate::registry::{MCP, SKILLS};
use crate::stack_files::{names_in, strings, toml_json};
use crate::text_checks::simple_name;
use serde_json::Value;
use std::path::Path;

pub const OLD_LAYOUT: &str = "this stack has the old layout: move the folders in roles/*/skills/ into skills-registry/, and list them in skills in each config";

pub(crate) fn check_configs(r: &mut Report) {
    let roles = r.stack.roles();
    for role in &roles {
        let dir = r.stack.root.join("roles").join(role);
        if dir.join("config").is_dir() {
            r.fail(
                &dir.join("config"),
                "this is the old layout. Give each mode its own folder: move config/<mode>.toml to <mode>/<mode>.toml, and put the plugin.json of the role in <role>/",
            );
            continue;
        }
        let own = dir.join(role).join(format!("{role}.toml"));
        if !own.is_file() {
            r.fail(&own, format!("role {role} has no {role}/{role}.toml"));
        }
        for mode in names_in(&dir).into_iter().filter(|m| dir.join(m).is_dir()) {
            let file = dir.join(&mode).join(format!("{mode}.toml"));
            if !file.is_file() {
                r.fail(&file, format!("each folder in roles/{role}/ is a mode, so it needs {mode}.toml"));
            }
        }
    }
    for mode in mode_names(&r.stack.root).unwrap_or_default().into_iter().filter(|m| m != "core") {
        let homes: Vec<&String> = roles
            .iter()
            .filter(|role| r.stack.root.join(format!("roles/{role}/{mode}/{mode}.toml")).is_file())
            .collect();
        let Some(file) = r.stack.config_of(&mode) else {
            continue;
        };
        if homes.len() > 1 {
            r.fail(&file, format!("another role has a mode named {mode}"));
        }
        if !toml_json(&file).map(|v| strings(&v["skills"])).unwrap_or_default().contains(&mode) {
            r.fail(&file, format!("skills must list {mode}, the skill of this mode"));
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

pub fn is_plugin_ref(text: &str) -> bool {
    let ok = |s: &str| simple_name(s, "._-");
    text.split_once('@').is_some_and(|(a, b)| ok(a) && ok(b))
}

fn offer(dir: &Path, suffix: &str) -> Vec<String> {
    names_in(dir)
        .into_iter()
        .filter_map(|n| match suffix {
            "" => dir.join(&n).join("SKILL.md").is_file().then_some(n),
            _ => n.strip_suffix(suffix).filter(|_| dir.join(&n).is_file()).map(str::to_string),
        })
        .collect()
}

fn missing(picked: &Value, skills: &[String], servers: &[String], core: bool) -> Vec<String> {
    let mut bad = Vec::new();
    if !core && picked.get("tools").is_some() {
        bad.push("tools (gone: a mode gets each tool in inherit, as its plugin needs them)".to_string());
    }
    for s in list(picked, "mcp").into_iter().filter(|s| !servers.contains(s)) {
        bad.push(format!("MCP server {s} (not in {MCP}/)"));
    }
    for s in list(picked, "skills").into_iter().filter(|s| !skills.contains(s)) {
        bad.push(format!("skill {s} (not in {SKILLS}/)"));
    }
    if !core {
        for p in list(picked, "plugins").into_iter().filter(|p| !is_plugin_ref(p)) {
            bad.push(format!("plugin {p} (use name@marketplace)"));
        }
    }
    bad
}

pub fn check_picks(r: &mut Report) {
    let skills = offer(&r.stack.root.join(SKILLS), "");
    let servers = offer(&r.stack.root.join(MCP), ".json");
    for mode in mode_names(&r.stack.root).unwrap_or_default() {
        let Some(file) = r.stack.config_of(&mode) else {
            continue;
        };
        let Ok(picked) = toml_json(&file) else {
            r.fail(&file, "is not valid TOML");
            continue;
        };
        let bad = missing(&picked, &skills, &servers, mode == "core");
        if !bad.is_empty() {
            r.fail(&file, format!("names what the stack does not have: {}", bad.join(", ")));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn names_each_pick_that_the_stack_lacks() {
        let skills = vec!["a".to_string()];
        let servers = vec!["s".to_string()];
        let picked = json!({ "skills": ["a", "b"], "mcp": ["s", "t"], "plugins": ["x@y", "z"], "tools": [] });
        let bad = missing(&picked, &skills, &servers, false);
        assert_eq!(bad.len(), 4, "{bad:?}");
        assert_eq!(missing(&picked, &skills, &servers, true).len(), 2);
        assert!(is_plugin_ref("a@b"));
        assert!(!is_plugin_ref("a"));
    }
}
