use crate::check_all::Report;
use crate::registry::{HOOKS, PLUGINS};
use crate::stack_files::{names_in, read_json, strings};
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;

pub(crate) fn check_names(r: &mut Report) {
    let file = r.stack.root.join(".agents/plugins/marketplace.json");
    if !file.is_file() {
        return;
    }
    let other = read_json(&file).unwrap_or(Value::Null);
    if other["name"] != r.stack.market["name"] {
        r.fail(
            &file,
            "the name differs from the name in .claude-plugin/marketplace.json. Give both marketplaces one name",
        );
    }
}

fn source_of(p: &Map<String, Value>) -> String {
    match p.get("source") {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Object(o)) => o.get("path").and_then(Value::as_str).unwrap_or("").to_string(),
        _ => String::new(),
    }
}

fn name_of(p: &Map<String, Value>) -> String {
    p.get("name").and_then(Value::as_str).unwrap_or("").to_string()
}

fn shared_rows(market: &Value) -> Vec<String> {
    let mut rows: Vec<String> = market["plugins"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
        .map(|p| (name_of(p), source_of(p)))
        .filter(|(_, s)| super::shared_plugin(s))
        .map(|(n, s)| format!("{n} {s}"))
        .collect();
    rows.sort();
    rows
}

pub fn check_market(r: &mut Report) {
    const MANIFEST: &str = ".claude-plugin/plugin.json";
    let stack = r.stack;
    let file = stack.root.join(".claude-plugin/marketplace.json");
    let listed: Vec<String> = stack.plugins().into_iter().map(source_of).collect();
    let mut folders = Vec::new();
    for role in names_in(&stack.root.join("roles")) {
        for mode in names_in(&stack.root.join("roles").join(&role)) {
            folders.push(format!("roles/{role}/{mode}"));
        }
    }
    for kind in [PLUGINS, HOOKS, "mods"] {
        folders.extend(names_in(&stack.root.join(kind)).into_iter().map(|name| format!("{kind}/{name}")));
    }
    for folder in folders.into_iter().filter(|f| stack.root.join(f).is_dir()) {
        let source = format!("./{folder}");
        if !listed.contains(&source) {
            r.fail(&file, format!("no plugin entry for {source}"));
        }
    }
    for p in stack.plugins() {
        let (name, source) = (name_of(p), source_of(p));
        let rest = source.trim_start_matches("./");
        if rest.starts_with("plugins/") && r.installed.contains_key(rest) {
            if rest != format!("{PLUGINS}/{name}") {
                r.fail(&file, format!("{name} must match its plugin folder"));
            }
            continue;
        }
        let config = if super::shared_plugin(&source) {
            stack.root.join(rest).join("plugin.json")
        } else {
            stack.root.join(rest).join(MANIFEST)
        };
        let own = read_json(&config).unwrap_or(Value::Null);
        if own["name"].as_str() != Some(name.as_str()) {
            r.fail(&file, format!("{name} must match the name in {}", stack.short(&config)));
        }
        if own["description"] != *p.get("description").unwrap_or(&Value::Null) {
            r.fail(&file, format!("the description of {name} must match the one in {}", stack.short(&config)));
        }
        let want = super::folder_type(rest);
        match own["extensions"]["com.whykothari.whystack"]["plugin-type"].as_str() {
            Some(kind) if super::PLUGIN_TYPES.contains(&kind) => {
                if want.is_some_and(|w| w != kind) {
                    let want = want.unwrap_or_default();
                    r.fail(&config, format!("plugin-type {kind} does not match its folder, which holds {want}s"));
                }
            }
            None => {}
            Some(_) => r.fail(&config, "plugin-type must be role, tool, hook, or mod"),
        }
    }
    for p in stack.plugins() {
        if source_of(p).starts_with("./roles/") && p.contains_key("mcpServers") {
            r.fail(
                &file,
                format!("role plugin {} must not set mcpServers. Put each server in a plugin in {PLUGINS}/, and name it in inherit", name_of(p)),
            );
        }
    }
    match stack.want_deps() {
        Ok(want) => {
            let have: Map<String, Value> = stack
                .plugins()
                .into_iter()
                .filter(|p| want.get(name_of(p)).is_some())
                .map(|p| (name_of(p), p.get("dependencies").cloned().unwrap_or(json!([]))))
                .collect();
            if want != Value::Object(have) {
                r.fail(
                    &file,
                    "the mode dependencies differ from the inherit lists in roles/*/<mode>/<mode>.toml. Run: whystack deps",
                );
            }
        }
        Err(e) => r.fail(&file, e),
    }
    let names: Vec<String> = stack.plugins().into_iter().map(name_of).collect();
    for mode in crate::roles::mode_names(&stack.root).unwrap_or_default() {
        let Some(path) = stack.config_of(&mode) else {
            continue;
        };
        let role = crate::Stack::role_of(&path);
        let own = format!("./roles/{role}/{mode}");
        if stack.plugins().into_iter().any(|p| name_of(p) == mode && source_of(p) != own) {
            r.fail(&path, format!("the mode {mode} has the name of a plugin, so inherit cannot tell them apart. Give the mode another name"));
        }
        match stack.mode_plugins(&mode) {
            Err(e) => r.fail(&path, e),
            Ok(list) => {
                let missing: Vec<String> = list.into_iter().filter(|p| !names.contains(p)).collect();
                if !missing.is_empty() {
                    r.fail(
                        &path,
                        format!("inherit names that are no plugin in {}: {}", stack.short(&file), missing.join(" ")),
                    );
                }
            }
        }
    }
    for p in stack.plugins() {
        let source = source_of(p);
        if let Some(folder) = source.strip_prefix(&format!("./{HOOKS}/")) {
            let dir = stack.root.join(HOOKS).join(folder);
            if name_of(p) != folder || p.contains_key("mcpServers") || p.contains_key("dependencies") {
                r.fail(&file, format!("hook plugin {folder} needs its folder name, no servers and no dependencies"));
            }
            for path in [MANIFEST, "hooks/hooks.json"] {
                if !dir.join(path).is_file() {
                    r.fail(&dir.join(path), "missing hook plugin file");
                }
            }
        }
        let Some(folder) = source.strip_prefix(&format!("./{PLUGINS}/")) else {
            continue;
        };
        if r.installed.contains_key(&format!("{PLUGINS}/{folder}")) {
            continue;
        }
        if p.get("mcpServers") != Some(&json!("./mcp.json")) || name_of(p) != folder || p.contains_key("dependencies") {
            r.fail(
                &file,
                format!(
                    "tool plugin {} needs mcpServers ./mcp.json, the name of its folder, and no dependencies",
                    name_of(p)
                ),
            );
        }
    }
    let unknown: BTreeSet<String> = stack
        .plugins()
        .into_iter()
        .flat_map(|p| strings(p.get("dependencies").unwrap_or(&Value::Null)))
        .filter(|d| !names.contains(d))
        .collect();
    if !unknown.is_empty() {
        r.fail(
            &file,
            format!("these dependencies are not plugins in it: {}", unknown.into_iter().collect::<Vec<_>>().join(" ")),
        );
    }
    let codex = stack.root.join(".agents/plugins/marketplace.json");
    let other = read_json(&codex).unwrap_or(Value::Null);
    let rows = shared_rows(&other);
    if shared_rows(&stack.market) != rows {
        r.fail(&codex, "its role, tool, and hook plugins must match .claude-plugin/marketplace.json");
    }
    if other["plugins"].as_array().map_or(0, Vec::len) != rows.len() {
        r.fail(&codex, "list only role, tool, and hook plugins; Codex cannot run the mods");
    }
}
