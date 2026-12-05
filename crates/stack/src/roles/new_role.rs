use super::{inherit_list, mode_name_free, write_deps};
use crate::stack_files::{check_name, owner_dir, parse, save, stack_lock, stack_path, text_of, top_file, write_new, yaml_quote};
use crate::plugins::{CLAUDE_MARKETPLACE, CODEX_MARKETPLACE, all_or_nothing, append_plugin, plugin_name_free, plugin_type, source_of};
use crate::find_stack::{root, stack};
use crate::text_checks::{first_table, toml_array};
use serde_json::{Value, json};
use std::fs;

pub fn mode_config(name: &str) -> String {
    format!(
        "# The {name} mode. whystack mode {name} applies it to a project.\n\
         # A profile in config/<profile>.toml overrides this file. Lists replace, except inherit, which adds up.\n\
         \n\
         # The plugins that this mode turns on with the role: tools, and other roles or sub-roles.\n\
         # whystack writes them as the dependencies of the role in .claude-plugin/marketplace.json.\n\
         inherit = []\n\
         \n\
         # mcp = []     # the core MCP servers of this mode, by name. No list: every one. The role and its tools bring their own.\n\
         # plugins = [] # outside plugins that this mode turns on, such as \"name@marketplace\".\n\
         \n\
         # [network]\n\
         # allow = []   # domains that agent shell commands can reach\n"
    )
}

pub fn profile_config(role: &str, name: &str) -> String {
    format!(
        "# The {name} profile of the {role} mode. whystack mode {name} applies it to a project.\n\
         # It overrides config/{role}.toml, and lists replace.\n\
         \n\
         # mcp = []     # a part of the MCP servers that the {role} mode has, by name\n\
         # plugins = [] # a part of the plugins in config/{role}.toml\n"
    )
}

pub fn new_role_json(body: &str) -> Result<String, String> {
    let value = parse(body)?;
    let _lock = stack_lock()?;
    let name = text_of(&value, "name")?;
    let description = text_of(&value, "description")?.trim();
    check_name(name)?;
    if description.is_empty() || description.contains('\n') {
        return Err("give a description of one line".to_string());
    }
    let dir = stack()?.join("roles").join(name);
    if dir.exists() {
        return Err(format!("a role named {name} already exists"));
    }
    mode_name_free(name)?;
    plugin_name_free(name)?;
    let source = source_of("roles", name);
    let pretty = |v: &Value| serde_json::to_string_pretty(v).unwrap_or_default() + "\n";
    let plugin = json!({
        "$schema": "https://agent-plugins.org/schemas/1.0.0/plugin.schema.json",
        "name": name, "version": "0.1.0", "description": description,
        "extensions": { "com.whykothari.whystack": { "plugin-type": "role" } },
    });
    let mcp = json!({ "$schema": "https://agent-plugins.org/schemas/1.0.0/mcp.schema.json", "mcpServers": {} });
    all_or_nothing(&dir, name, || {
        write_new(&dir.join("plugin.json"), &pretty(&plugin))?;
        write_new(&dir.join("mcp.json"), &pretty(&mcp))?;
        write_new(
            &dir.join("config").join(format!("{name}.toml")),
            &mode_config(name),
        )?;
        write_new(
            &dir.join("skills").join(name).join("SKILL.md"),
            &format!(
                "---\nname: {name}\ndescription: {}\n---\n\n# {name}\n\nWrite the shared rules of this mode here. Name its profiles, and when to use each one.\n",
                yaml_quote(description)
            ),
        )?;
        let quote = |t: &str| Value::String(t.to_string());
        let claude = format!(
            "    {{\n      \"name\": {},\n      \"source\": {},\n      \"description\": {},\n      \"strict\": false,\n      \"mcpServers\": \"./mcp.json\"\n    }}",
            quote(name),
            quote(&source),
            quote(description)
        );
        let codex = format!(
            "    {{\n      \"name\": {},\n      \"source\": {{\n        \"source\": \"local\",\n        \"path\": {}\n      }},\n      \"policy\": {{\n        \"installation\": \"AVAILABLE\",\n        \"authentication\": \"ON_INSTALL\"\n      }},\n      \"category\": \"Productivity\"\n    }}",
            quote(name),
            quote(&source)
        );
        append_plugin(CLAUDE_MARKETPLACE, &claude)?;
        append_plugin(CODEX_MARKETPLACE, &codex)
    })?;
    Ok(json!({ "ok": true, "path": format!("roles/{name}") }).to_string())
}

pub fn new_profile_json(body: &str) -> Result<String, String> {
    let value = parse(body)?;
    let _lock = stack_lock()?;
    let role = text_of(&value, "role")?;
    let name = text_of(&value, "name")?;
    let description = text_of(&value, "description")?.trim();
    check_name(role)?;
    check_name(name)?;
    if role == "core" {
        return Err("core is the base of every mode, so it has no profiles".to_string());
    }
    if description.is_empty() || description.contains('\n') {
        return Err("give a description of one line".to_string());
    }
    let dir = owner_dir(&format!("roles/{role}"))?;
    let config = dir.join("config").join(format!("{name}.toml"));
    if config.exists() {
        return Err(format!("{role} already has a profile named {name}"));
    }
    mode_name_free(name)?;
    plugin_name_free(name)?;
    let skill = dir.join("skills").join(name);
    if !skill.join("SKILL.md").is_file() {
        write_new(
            &skill.join("SKILL.md"),
            &format!(
                "---\nname: {name}\ndescription: {}\ndisable-model-invocation: true\n---\n\n# {name}\n\nWrite what this profile does that the {role} mode does not.\n",
                yaml_quote(description)
            ),
        )?;
        write_new(
            &skill.join("agents/openai.yaml"),
            "policy:\n  allow_implicit_invocation: false\n",
        )?;
    }
    write_new(&config, &profile_config(role, name))?;
    Ok(json!({ "ok": true, "path": format!("roles/{role}/config/{name}.toml") }).to_string())
}

pub fn role_tools_json(body: &str) -> Result<String, String> {
    let value = parse(body)?;
    let lock = stack_lock()?;
    let role = text_of(&value, "role")?;
    check_name(role)?;
    let wanted: Vec<String> = value["tools"]
        .as_array()
        .ok_or("tools is missing")?
        .iter()
        .filter_map(|t| t.as_str().map(str::to_string))
        .collect();
    let (_, text) = top_file(CLAUDE_MARKETPLACE)?;
    let market: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let stack_dir = stack()?;
    let tool_names: Vec<String> = market["plugins"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter(|p| plugin_type(&stack_dir, p) == "tool")
        .filter_map(|p| p["name"].as_str().map(str::to_string))
        .collect();
    if let Some(bad) = wanted.iter().find(|t| !tool_names.contains(t)) {
        return Err(format!("{bad} is not a tool plugin in the marketplace"));
    }
    let path = format!("roles/{role}/config/{role}.toml");
    let full = stack_path(&path)?;
    let text = fs::read_to_string(&full).map_err(|e| format!("cannot read {path}: {e}"))?;
    let (old, span) = inherit_list(&text)?;
    let mut list: Vec<String> = old
        .into_iter()
        .filter(|e| !tool_names.contains(e))
        .collect();
    list.extend(wanted);
    let new_text = match span {
        Some((start, end)) => {
            let one_line = !text[start..end].contains('\n');
            format!(
                "{}{}{}",
                &text[..start],
                toml_array(&list, one_line),
                &text[end..]
            )
        }
        None => {
            let at = first_table(&text);
            let sep = if at > 0 && !text[..at].ends_with('\n') {
                "\n"
            } else {
                ""
            };
            format!(
                "{}{sep}inherit = {}\n{}",
                &text[..at],
                toml_array(&list, true),
                &text[at..]
            )
        }
    };
    save(&full, &path, &new_text)?;
    let deps = write_deps(&root()?);
    if let Err(e) = deps {
        return Err(match whystack_base::safe_write::write(&full, &text, None) {
            Ok(()) => format!("{e}. The page put {path} back as it was"),
            Err(w) => format!("{e}. The page could not put {path} back: {w}"),
        });
    }
    drop(lock);
    Ok(json!({ "ok": true, "inherit": list }).to_string())
}
