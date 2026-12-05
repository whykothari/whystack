mod check_marketplaces;

pub use check_marketplaces::*;

use crate::stack_files::{check_name, read_json, no_links, parse, save, stack_lock, text_of, top_file, write_new, yaml_quote};
use crate::roles::mode_name_free;
use crate::find_stack::stack;
use crate::text_checks::json_match;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

pub const CLAUDE_MARKETPLACE: &str = ".claude-plugin/marketplace.json";

pub const CODEX_MARKETPLACE: &str = ".agents/plugins/marketplace.json";

pub const PLUGIN_TYPES: [&str; 3] = ["role", "tool", "mod"];

pub fn plugin_type(stack: &Path, entry: &Value) -> String {
    let source = entry["source"]
        .as_str()
        .or_else(|| entry["source"]["path"].as_str())
        .unwrap_or("")
        .trim_start_matches("./");
    let dir = stack.join(source);
    for file in ["plugin.json", ".claude-plugin/plugin.json"] {
        let value = read_json(&dir.join(file)).unwrap_or(Value::Null);
        if let Some(kind) = value["extensions"]["com.whykothari.whystack"]["plugin-type"].as_str()
            && PLUGIN_TYPES.contains(&kind)
        {
            return kind.to_string();
        }
    }
    match source.split('/').next() {
        Some("roles") => "role",
        Some("tools") => "tool",
        Some("mods") => "mod",
        _ => "",
    }
    .to_string()
}

pub fn source_of(kind: &str, name: &str) -> String {
    format!("./{kind}/{name}")
}

pub fn plugin_name_free(name: &str) -> Result<(), String> {
    for path in [CLAUDE_MARKETPLACE, CODEX_MARKETPLACE] {
        if plugin_names(path)?.iter().any(|n| n == name) {
            return Err(format!("{path} already has a plugin named {name}"));
        }
    }
    Ok(())
}

pub fn plugin_names(path: &str) -> Result<Vec<String>, String> {
    let (_, text) = top_file(path)?;
    let value: Value =
        serde_json::from_str(&text).map_err(|e| format!("{path} is not valid JSON: {e}"))?;
    let list = value["plugins"]
        .as_array()
        .ok_or_else(|| format!("{path} has no plugins list"))?;
    Ok(list
        .iter()
        .filter_map(|p| p["name"].as_str().map(str::to_string))
        .collect())
}

pub fn plugin_spans(text: &str) -> Result<(Vec<(usize, usize)>, usize), String> {
    let key = text
        .find("\"plugins\"")
        .ok_or("the marketplace has no plugins")?;
    let open = key + text[key..].find('[').ok_or("plugins is not a list")?;
    let close = json_match(text, open).ok_or("the plugins list has no end")?;
    let mut spans = Vec::new();
    let mut i = open + 1;
    while i < close {
        if text.as_bytes()[i] == b'{' {
            let end = json_match(text, i).ok_or("a plugin has no end")?;
            spans.push((i, end + 1));
            i = end;
        }
        i += 1;
    }
    Ok((spans, close))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_only_its_own_plugin_entry() {
        let text = "{\n  \"plugins\": [\n    {\"name\": \"a\"},\n    {\"name\": \"b\"},\n    {\"name\": \"c\"}\n  ]\n}\n";
        let parse = |t: &str| serde_json::from_str::<Value>(t).unwrap()["plugins"].clone();
        for (gone, left) in [("a", ["b", "c"]), ("b", ["a", "c"]), ("c", ["a", "b"])] {
            let out = without_plugin(text, gone).unwrap().unwrap();
            assert_eq!(
                parse(&out),
                json!(left.map(|n| json!({ "name": n }))),
                "{gone}"
            );
        }
        assert_eq!(without_plugin(text, "z").unwrap(), None);
        let one = "{\n  \"plugins\": [\n    {\"name\": \"a\"}\n  ]\n}\n";
        assert_eq!(
            parse(&without_plugin(one, "a").unwrap().unwrap()),
            json!([])
        );
    }

    #[test]
    fn reads_the_type_from_plugin_json_then_the_folder() {
        let dir = std::env::temp_dir().join(format!("whystack-type-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("roles/x")).unwrap();
        fs::create_dir_all(dir.join("mods/y/.claude-plugin")).unwrap();
        fs::create_dir_all(dir.join("tools/z")).unwrap();
        let typed = |t: &str| json!({ "extensions": { "com.whykothari.whystack": { "plugin-type": t } } }).to_string();
        fs::write(dir.join("roles/x/plugin.json"), typed("tool")).unwrap();
        fs::write(dir.join("mods/y/.claude-plugin/plugin.json"), typed("mod")).unwrap();
        fs::write(dir.join("tools/z/plugin.json"), typed("other")).unwrap();
        assert_eq!(plugin_type(&dir, &json!({ "source": "./roles/x" })), "tool");
        assert_eq!(plugin_type(&dir, &json!({ "source": { "path": "./mods/y" } })), "mod");
        assert_eq!(plugin_type(&dir, &json!({ "source": "./tools/z" })), "tool");
        assert_eq!(plugin_type(&dir, &json!({ "source": "./roles/none" })), "role");
        assert_eq!(plugin_type(&dir, &json!({ "source": "./other/w" })), "");
        fs::remove_dir_all(&dir).unwrap();
    }
}
