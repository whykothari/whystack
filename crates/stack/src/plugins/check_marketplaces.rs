use crate::check_all::Report;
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
        r.fail(&file, "the name differs from the name in .claude-plugin/marketplace.json. Give both marketplaces one name");
    }
}

fn source_of(p: &Map<String, Value>) -> String {
    match p.get("source") {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Object(o)) => o
            .get("path")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        _ => String::new(),
    }
}

fn name_of(p: &Map<String, Value>) -> String {
    p.get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn role_and_tool_rows(market: &Value) -> Vec<String> {
    let mut rows: Vec<String> = market["plugins"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
        .map(|p| (name_of(p), source_of(p)))
        .filter(|(_, s)| s.starts_with("./roles/") || s.starts_with("./tools/"))
        .map(|(n, s)| format!("{n} {s}"))
        .collect();
    rows.sort();
    rows
}

pub fn check_market(r: &mut Report) {
    let stack = r.stack;
    let file = stack.root.join(".claude-plugin/marketplace.json");
    let listed: Vec<String> = stack.plugins().into_iter().map(source_of).collect();
    for kind in ["roles", "tools", "mods"] {
        for name in names_in(&stack.root.join(kind)) {
            if !stack.root.join(kind).join(&name).is_dir() {
                continue;
            }
            let source = format!("./{kind}/{name}");
            if !listed.contains(&source) {
                r.fail(&file, format!("no plugin entry for {source}"));
            }
        }
    }
    for p in stack.plugins() {
        let (name, source) = (name_of(p), source_of(p));
        let rest = source.trim_start_matches("./");
        let config = if source.starts_with("./roles/") || source.starts_with("./tools/") {
            stack.root.join(rest).join("plugin.json")
        } else {
            stack.root.join(rest).join(".claude-plugin/plugin.json")
        };
        let own = read_json(&config).unwrap_or(Value::Null);
        if own["name"].as_str() != Some(name.as_str()) {
            r.fail(
                &file,
                format!("{name} must match the name in {}", stack.short(&config)),
            );
        }
        if own["description"] != *p.get("description").unwrap_or(&Value::Null) {
            r.fail(
                &file,
                format!(
                    "the description of {name} must match the one in {}",
                    stack.short(&config)
                ),
            );
        }
        let want = ["role", "tool", "mod"]
            .into_iter()
            .find(|k| source.starts_with(&format!("./{k}s/")));
        match own["extensions"]["com.whykothari.whystack"]["plugin-type"].as_str() {
            Some(kind @ ("role" | "tool" | "mod")) => {
                if want.is_some_and(|w| w != kind) {
                    let want = want.unwrap_or_default();
                    r.fail(&config, format!("plugin-type {kind} does not match its folder, which holds {want}s"));
                }
            }
            None => {}
            Some(_) => r.fail(&config, "plugin-type must be role, tool, or mod"),
        }
    }
    for p in stack.plugins() {
        if source_of(p).starts_with("./roles/") && p.get("mcpServers") != Some(&json!("./mcp.json"))
        {
            r.fail(
                &file,
                format!("role plugin {} needs mcpServers ./mcp.json", name_of(p)),
            );
        }
    }
    match stack.want_deps() {
        Ok(want) => {
            let have: Map<String, Value> = stack
                .plugins()
                .into_iter()
                .filter(|p| want.get(name_of(p)).is_some())
                .map(|p| {
                    (
                        name_of(p),
                        p.get("dependencies").cloned().unwrap_or(json!([])),
                    )
                })
                .collect();
            if want != Value::Object(have) {
                r.fail(&file, "the role dependencies differ from the inherit lists in roles/*/config. Run: whystack deps");
            }
        }
        Err(e) => r.fail(&file, e),
    }
    let names: Vec<String> = stack.plugins().into_iter().map(name_of).collect();
    let mut modes: Vec<(String, String)> = Vec::new();
    for role in stack.roles() {
        let dir = stack.root.join(format!("roles/{role}/config"));
        for config in names_in(&dir).into_iter().filter(|n| n.ends_with(".toml")) {
            let path = dir.join(&config);
            let mode = config.trim_end_matches(".toml").to_string();
            if let Some((_, other)) = modes.iter().find(|(m, _)| *m == mode) {
                r.fail(&path, format!("the mode {mode} is also in roles/{other}/config. Give each mode its own name"));
            }
            let own = format!("./roles/{role}");
            if stack.plugins().into_iter().any(|p| name_of(p) == mode && !(mode == role && source_of(p) == own)) {
                r.fail(&path, format!("the mode {mode} has the name of a plugin, so inherit cannot tell them apart. Give the mode another name"));
            }
            modes.push((mode, role.clone()));
            match stack.mode_plugins(config.trim_end_matches(".toml")) {
                Err(e) => r.fail(&path, e),
                Ok(list) => {
                    let missing: Vec<String> =
                        list.into_iter().filter(|p| !names.contains(p)).collect();
                    if !missing.is_empty() {
                        r.fail(
                            &path,
                            format!(
                                "inherit names that are no plugin in {}: {}",
                                stack.short(&file),
                                missing.join(" ")
                            ),
                        );
                    }
                }
            }
        }
    }
    for p in stack.plugins() {
        let source = source_of(p);
        let Some(folder) = source.strip_prefix("./tools/") else {
            continue;
        };
        if p.get("mcpServers") != Some(&json!("./mcp.json"))
            || name_of(p) != folder
            || p.contains_key("dependencies")
        {
            r.fail(&file, format!("tool plugin {} needs mcpServers ./mcp.json, the name of its folder, and no dependencies", name_of(p)));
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
            format!(
                "these dependencies are not plugins in it: {}",
                unknown.into_iter().collect::<Vec<_>>().join(" ")
            ),
        );
    }
    let codex = stack.root.join(".agents/plugins/marketplace.json");
    let other = read_json(&codex).unwrap_or(Value::Null);
    let rows = role_and_tool_rows(&other);
    if role_and_tool_rows(&stack.market) != rows {
        r.fail(
            &codex,
            "its role and tool plugins must match .claude-plugin/marketplace.json",
        );
    }
    if other["plugins"].as_array().map_or(0, Vec::len) != rows.len() {
        r.fail(
            &codex,
            "list only role and tool plugins; Codex cannot run the mods",
        );
    }
}
