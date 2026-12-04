use super::*;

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

pub fn append_plugin(path: &str, entry: &str) -> Result<(), String> {
    let (full, text) = top_file(path)?;
    let (spans, close) = plugin_spans(&text)?;
    let new_text = match spans.last() {
        Some(&(_, end)) => format!("{},\n{entry}{}", &text[..end], &text[end..]),
        None => format!(
            "{}\n{entry}\n  {}",
            text[..close].trim_end(),
            &text[close..]
        ),
    };
    save(&full, path, &new_text)
}

pub fn new_tool_json(body: &str) -> Result<String, String> {
    let value = parse(body)?;
    let _lock = stack_lock()?;
    let name = text_of(&value, "name")?;
    let description = text_of(&value, "description")?.trim();
    check_name(name)?;
    if description.is_empty() || description.contains('\n') {
        return Err("give a description of one line".to_string());
    }
    let dir = stack()?.join("tools").join(name);
    if dir.exists() {
        return Err(format!("a tool named {name} already exists"));
    }
    mode_name_free(name)?;
    plugin_name_free(name)?;
    let source = source_of("tools", name);
    let desc = Value::String(description.to_string());
    let plugin = json!({ "name": name, "description": description, "version": "0.1.0", "extensions": { "com.whykothari.whystack": { "plugin-type": "tool" } } });
    let mcp = json!({ "$schema": "https://agent-plugins.org/schemas/1.0.0/mcp.schema.json", "mcpServers": {} });
    let pretty = |v: &Value| serde_json::to_string_pretty(v).unwrap_or_default() + "\n";
    let claude = format!(
        "    {{\n      \"name\": {},\n      \"source\": {},\n      \"description\": {desc},\n      \"strict\": false,\n      \"mcpServers\": \"./mcp.json\"\n    }}",
        Value::String(name.to_string()),
        Value::String(source.clone())
    );
    let codex = format!(
        "    {{\n      \"name\": {},\n      \"source\": {{\n        \"source\": \"local\",\n        \"path\": {}\n      }},\n      \"policy\": {{\n        \"installation\": \"AVAILABLE\",\n        \"authentication\": \"ON_INSTALL\"\n      }},\n      \"category\": \"Productivity\"\n    }}",
        Value::String(name.to_string()),
        Value::String(source)
    );
    all_or_nothing(&dir, name, || {
        write_new(&dir.join("plugin.json"), &pretty(&plugin))?;
        write_new(&dir.join("mcp.json"), &pretty(&mcp))?;
        write_new(
            &dir.join("skills").join(name).join("SKILL.md"),
            &format!(
                "---\nname: {name}\ndescription: {}\ndisable-model-invocation: true\n---\n\n# {name}\n\nSay how agents use {name}.\n",
                yaml_quote(description)
            ),
        )?;
        write_new(
            &dir.join("skills").join(name).join("agents/openai.yaml"),
            "policy:\n  allow_implicit_invocation: false\n",
        )?;
        append_plugin(CLAUDE_MARKETPLACE, &claude)?;
        append_plugin(CODEX_MARKETPLACE, &codex)
    })?;
    Ok(json!({ "ok": true, "path": format!("tools/{name}") }).to_string())
}

pub fn stack_lock() -> Result<crate::repo::RunLock, String> {
    crate::repo::stack_writer()
}

pub fn all_or_nothing(
    dir: &Path,
    name: &str,
    make: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    let had: Vec<bool> = [CLAUDE_MARKETPLACE, CODEX_MARKETPLACE]
        .into_iter()
        .map(|path| plugin_names(path).map(|n| n.iter().any(|n| n == name)))
        .collect::<Result<_, _>>()?;
    let result = make();
    if result.is_err() {
        if dir.is_dir() && no_links(dir).is_ok() {
            let _ = fs::remove_dir_all(dir);
        }
        for (path, had) in [CLAUDE_MARKETPLACE, CODEX_MARKETPLACE].into_iter().zip(had) {
            if !had {
                let _ = remove_plugin(path, name);
            }
        }
    }
    result
}

pub fn remove_plugin(path: &str, name: &str) -> Result<(), String> {
    let (full, text) = top_file(path)?;
    match without_plugin(&text, name)? {
        Some(new_text) => save(&full, path, &new_text),
        None => Ok(()),
    }
}

pub fn without_plugin(text: &str, name: &str) -> Result<Option<String>, String> {
    let (spans, _) = plugin_spans(text)?;
    let named = |&(start, end): &(usize, usize)| {
        serde_json::from_str::<Value>(&text[start..end]).is_ok_and(|v| v["name"] == name)
    };
    let Some(i) = spans.iter().position(named) else {
        return Ok(None);
    };
    let (start, end) = spans[i];
    let new_text = if i > 0 {
        format!("{}{}", &text[..spans[i - 1].1], &text[end..])
    } else if let Some(&(next, _)) = spans.get(1) {
        format!("{}{}", &text[..start], &text[next..])
    } else {
        format!("{}{}", text[..start].trim_end(), &text[end..])
    };
    Ok(Some(new_text))
}

pub fn write_new(file: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = file.parent() {
        make_dir(parent)?;
    }
    write_file(file, text)
}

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
