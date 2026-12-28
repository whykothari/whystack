use super::*;
use changes::Changes;
use whystack_base::json_paths::pretty;
use whystack_stack::{
    plugins::*,
    roles::mode_name_free_in,
    stack_files::{check_name, read_json, text_of},
};

pub(super) const AGENTS: [&str; 6] = ["claude", "codex", "antigravity", "copilot", "cursor", "grok"];

pub(super) fn selected(body: &Value) -> Result<Vec<&str>, String> {
    let mut out = vec![];
    for item in body["agents"].as_array().ok_or("expected an agents list")? {
        let agent = item
            .as_str()
            .map(agents::canonical)
            .filter(|v| AGENTS.contains(v))
            .ok_or("This agent has no command hooks")?;
        if !out.contains(&agent) {
            out.push(agent);
        }
    }
    Ok(out)
}

pub(super) fn switch(c: &mut Changes, stack: &Path, id: &str, agents: &[&str], on: bool) -> Result<(), String> {
    use whystack_base::toml_text::{parse, quote, to_toml};
    use whystack_providers::plugins::set_line;

    let text = c.text(&stack.join("agents/stack.toml"))?;
    let mut expected = parse(text)?;
    let mut edited = text.clone();
    let key = quote(id);
    for &agent in agents {
        if agents::get(agent).is_some() {
            continue;
        }
        let (table, field, keys) = if agent == "claude" {
            ("claude.enabledPlugins".to_owned(), key.as_str(), vec![agent, "enabledPlugins", id])
        } else {
            (format!("codex.plugins.{key}"), "enabled", vec![agent, "plugins", id, "enabled"])
        };
        let mut at = &mut expected;
        for k in keys {
            if !(at.is_object() || at.is_null()) {
                return Err(format!("invalid {agent} plugin table"));
            }
            at = &mut at[k];
        }
        if *at != on {
            *at = json!(on);
            edited = set_line(&edited, &table, field, Some(if on { "true" } else { "false" }));
        }
    }
    if parse(&edited).as_ref() != Ok(&expected) {
        edited = to_toml(&expected);
        if parse(&edited)? != expected {
            return Err("cannot safely edit stack plugin settings".into());
        }
    }
    *text = edited;
    Ok(())
}

pub(super) fn free(stack: &Path, name: &str) -> Result<(), String> {
    check_name(name)?;
    mode_name_free_in(stack, name)?;
    for path in [CLAUDE_MARKETPLACE, CODEX_MARKETPLACE] {
        let doc = read_json(&stack.join(path))?;
        if doc["plugins"].as_array().ok_or("missing plugins list")?.iter().any(|p| p["name"] == name) {
            return Err(format!("{name} already exists"));
        }
    }
    Ok(())
}

fn hook_text(body: &Value) -> Result<String, String> {
    let text = if let Some(value) = body.get("json") {
        if body.get("entries").is_some() {
            return Err("choose json or entries".into());
        }
        value.as_str().ok_or("json must be text")?.to_owned()
    } else {
        let mut hooks = json!({});
        for e in body["entries"].as_array().ok_or("give json or entries")? {
            let event = text_of(e, "event")?;
            let mut raw = json!({"type":"command","command":text_of(e,"command")?});
            for k in ["timeout", "onFailure"] {
                if !e[k].is_null() {
                    raw[k] = e[k].clone();
                }
            }
            let mut group = json!({"hooks":[raw]});
            if !e["matcher"].is_null() {
                group["matcher"] = e["matcher"].clone();
            }
            hooks.as_object_mut().unwrap().entry(event).or_insert(json!([])).as_array_mut().unwrap().push(group);
        }
        pretty(&json!({"hooks":hooks}))
    };
    validate(&text)?;
    Ok(text)
}

pub(super) fn validate(text: &str) -> Result<(), String> {
    let doc: Value = serde_json::from_str(text).map_err(|e| format!("invalid hooks.json: {e}"))?;
    let events = doc["hooks"].as_object().filter(|o| !o.is_empty()).ok_or("expected a nonempty hooks object")?;
    for (event, groups) in events {
        if event.trim().is_empty() || matches!(event.as_str(), "state" | "modules") {
            return Err("invalid hook event".into());
        }
        for g in groups.as_array().filter(|a| !a.is_empty()).ok_or("each event needs a list of hook groups")? {
            if g.get("matcher").is_some_and(|v| !v.is_string()) {
                return Err("matcher must be text".into());
            }
            for h in g["hooks"].as_array().filter(|a| !a.is_empty()).ok_or("each group needs a nonempty hooks array")? {
                let field = match h.get("type").map(Value::as_str).unwrap_or(Some("command")) {
                    Some("command") => "command",
                    Some("prompt" | "agent") => "prompt",
                    Some("http") => "url",
                    Some("mcp_tool") => "tool",
                    _ => return Err("invalid hook type".into()),
                };
                if text_of(h, field)?.trim().is_empty() {
                    return Err(format!("{field} cannot be empty"));
                }
                if h.get("timeout").is_some_and(|v| !v.is_u64()) || h.get("onFailure").is_some_and(|v| !v.is_string()) {
                    return Err("expected integer timeout and text onFailure".into());
                }
            }
        }
    }
    Ok(())
}

fn with_codex_hooks(mut manifest: Value) -> Value {
    manifest["extensions"]["com.openai"]["hooks"] = json!("./hooks/hooks.json");
    manifest
}

pub(super) fn save(c: &mut Changes, stack: &Path, body: &Value) -> Result<String, String> {
    let name = text_of(body, "name")?;
    check_name(name)?;
    let text = hook_text(body)?;
    let root = stack.join("hooks").join(name);
    let file = root.join("hooks/hooks.json");
    if body["new"].as_bool().ok_or("new must be a boolean")? {
        free(stack, name)?;
        if root.exists() {
            return Err(format!("hooks/{name} already exists"));
        }
        let desc = body["description"].as_str().unwrap_or(name);
        let manifest = json!({"$schema":PLUGIN_SCHEMA,"name":name,"version":"0.1.0","description":desc,
            "extensions":{"com.whykothari.whystack":{"plugin-type":"hook"}}});
        *c.text(&root.join(".claude-plugin/plugin.json"))? = pretty(&manifest);
        *c.text(&root.join("plugin.json"))? = pretty(&with_codex_hooks(manifest));
        let entry = market_entry(name, &source_of("hooks", name), desc, false);
        let selected = selected(body)?;
        for (path, after) in market_files(stack, &[entry])? {
            let agent = if path == CLAUDE_MARKETPLACE { "claude" } else { "codex" };
            let market = read_json(&stack.join(&path))?;
            let id = format!("{name}@{}", text_of(&market, "name")?);
            switch(c, stack, &id, &[agent], selected.contains(&agent))?;
            *c.text(&stack.join(path))? = after;
        }
    } else {
        read_json(&file)?;
        let doc = read_json(&root.join("plugin.json"))?;
        if doc["extensions"]["com.whykothari.whystack"]["plugin-type"] != "hook" || !file.is_file() {
            return Err("expected an existing stack hook plugin".into());
        }
        if doc["extensions"]["com.openai"]["hooks"].is_null() {
            *c.text(&root.join("plugin.json"))? = pretty(&with_codex_hooks(doc));
        }
    }
    *c.text(&file)? = text;
    Ok(name.to_owned())
}
