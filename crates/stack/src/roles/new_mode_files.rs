use crate::plugins::{CLAUDE_MARKETPLACE, CODEX_MARKETPLACE, source_of, with_plugin};
use crate::registry::{SKILLS, mode_path};
use crate::stack_files::{top_file, yaml_quote};
use crate::text_checks::toml_array;
use serde_json::{Value, json};
use std::path::Path;

#[derive(Default)]
pub struct Lists {
    pub inherit: Vec<String>,
    pub skills: Vec<String>,
    pub mcp: Vec<String>,
    pub plugins: Vec<String>,
}

pub type Files = Vec<(String, String)>;

pub fn names(value: &Value, key: &str) -> Result<Vec<String>, String> {
    let bad = || format!("{key} must be a list of names");
    let list = match &value[key] {
        Value::Null => return Ok(Vec::new()),
        Value::Array(items) => {
            items.iter().map(|v| v.as_str().map(str::to_string).ok_or_else(bad)).collect::<Result<Vec<_>, _>>()?
        }
        _ => return Err(bad()),
    };
    let mut out: Vec<String> = Vec::new();
    for name in list {
        if !out.contains(&name) {
            out.push(name);
        }
    }
    Ok(out)
}

fn list_line(key: &str, list: &[String], empty: &str, about: &str) -> String {
    if list.is_empty() { format!("{empty}\n") } else { format!("# {about}\n{key} = {}\n", toml_array(list, true)) }
}

fn config_text(head: &str, lists: &Lists) -> String {
    let skills = toml_array(&lists.skills, true);
    let inherit = toml_array(&lists.inherit, true);
    let mcp = list_line(
        "mcp",
        &lists.mcp,
        "# mcp = []     # the MCP servers of this mode, by name in mcp-registry/. Tools bring their own.",
        "The MCP servers of this mode, by name in mcp-registry/. Tools bring their own.",
    );
    let plugins = list_line(
        "plugins",
        &lists.plugins,
        "# plugins = [] # outside plugins that this mode turns on, such as \"name@marketplace\".",
        "Outside plugins that this mode turns on, as name@marketplace.",
    );
    let gap = if lists.mcp.is_empty() && lists.plugins.is_empty() { "" } else { "\n" };
    format!(
        "{head}\
         \n\
         # The plugins that this mode turns on: tools, and other roles or sub-roles.\n\
         # whystack writes them as the dependencies of this mode in .claude-plugin/marketplace.json.\n\
         inherit = {inherit}\n\
         \n\
         # The skills of this mode, by name in skills-registry/. whystack copies them into the plugin of this mode.\n\
         skills = {skills}\n\
         \n\
         {mcp}{gap}{plugins}"
    )
}

pub fn mode_config(name: &str, lists: &Lists) -> String {
    config_text(
        &format!(
            "# The {name} role. whystack mode {name} applies it to a project.\n\
             # Each sub-role is a folder next to this one: a plugin of its own, with whole lists. It inherits nothing from this file.\n"
        ),
        lists,
    )
}

pub fn sub_role_config(role: &str, name: &str, lists: &Lists) -> String {
    config_text(
        &format!(
            "# The {name} sub-role of {role}. A plugin of its own, with whole lists: it inherits nothing from {role}.\n\
             # Sync with role on its page copies changes from the role that you pick.\n"
        ),
        lists,
    )
}

fn entries(name: &str, source: &str, description: &str) -> (String, String) {
    let quote = |t: &str| Value::String(t.to_string());
    let claude = format!(
        "    {{\n      \"name\": {},\n      \"source\": {},\n      \"description\": {},\n      \"strict\": false\n    }}",
        quote(name),
        quote(source),
        quote(description)
    );
    let codex = format!(
        "    {{\n      \"name\": {},\n      \"source\": {{\n        \"source\": \"local\",\n        \"path\": {}\n      }},\n      \"policy\": {{\n        \"installation\": \"AVAILABLE\",\n        \"authentication\": \"ON_INSTALL\"\n      }},\n      \"category\": \"Productivity\"\n    }}",
        quote(name),
        quote(source)
    );
    (claude, codex)
}

fn skill_files(stack: &Path, role: &str, name: &str, description: &str) -> Files {
    if role == name {
        return vec![(
            format!("{SKILLS}/{name}/SKILL.md"),
            format!(
                "---\nname: {name}\ndescription: {}\n---\n\n# {name}\n\nWrite the shared rules of this role here. Name its sub-roles, and when to use each one.\n",
                yaml_quote(description)
            ),
        )];
    }
    if stack.join(SKILLS).join(name).join("SKILL.md").is_file() {
        return Vec::new();
    }
    vec![
        (
            format!("{SKILLS}/{name}/SKILL.md"),
            format!(
                "---\nname: {name}\ndescription: {}\ndisable-model-invocation: true\n---\n\n# {name}\n\nWrite what this sub-role does that the {role} role does not.\n",
                yaml_quote(description)
            ),
        ),
        (format!("{SKILLS}/{name}/agents/openai.yaml"), "policy:\n  allow_implicit_invocation: false\n".to_string()),
    ]
}

pub fn role_files(stack: &Path, role: &str, name: &str, description: &str, lists: &Lists) -> Result<Files, String> {
    let pretty = |v: &Value| serde_json::to_string_pretty(v).unwrap_or_default() + "\n";
    let plugin = json!({
        "$schema": "https://agent-plugins.org/schemas/1.0.0/plugin.schema.json",
        "name": name, "version": "0.1.0", "description": description,
        "extensions": { "com.whykothari.whystack": { "plugin-type": "role" } },
    });
    let (claude, codex) = entries(name, &source_of("roles", &format!("{role}/{name}")), description);
    let (_, claude_text) = top_file(CLAUDE_MARKETPLACE)?;
    let (_, codex_text) = top_file(CODEX_MARKETPLACE)?;
    let config = if role == name { mode_config(name, lists) } else { sub_role_config(role, name, lists) };
    let mut files =
        vec![(format!("roles/{role}/{name}/plugin.json"), pretty(&plugin)), (mode_path(role, name), config)];
    files.extend(skill_files(stack, role, name, description));
    files.push((CLAUDE_MARKETPLACE.to_string(), with_plugin(&claude_text, &claude)?));
    files.push((CODEX_MARKETPLACE.to_string(), with_plugin(&codex_text, &codex)?));
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_the_old_config_when_the_lists_are_empty() {
        let lists = Lists { skills: vec!["x".into()], ..Lists::default() };
        let text = mode_config("x", &lists);
        assert!(text.contains("inherit = []\n"));
        assert!(text.contains("skills = [\"x\"]\n"));
        assert!(text.contains("# mcp = []"));
        assert!(text.contains("# plugins = []"));
        assert!(toml::from_str::<toml::Table>(&text).is_ok());
    }

    #[test]
    fn writes_each_list_that_has_names() {
        let lists = Lists {
            inherit: vec!["figma".into()],
            skills: vec!["x".into(), "tdd".into()],
            mcp: vec!["notion".into()],
            plugins: vec!["canva@canva-skills".into()],
        };
        for text in [mode_config("x", &lists), sub_role_config("r", "x", &lists)] {
            let table: toml::Table = toml::from_str(&text).unwrap();
            assert_eq!(table["inherit"].as_array().unwrap().len(), 1, "{text}");
            assert_eq!(table["skills"].as_array().unwrap().len(), 2);
            assert_eq!(table["mcp"][0].as_str(), Some("notion"));
            assert_eq!(table["plugins"][0].as_str(), Some("canva@canva-skills"));
        }
    }

    #[test]
    fn reads_name_lists_once_each() {
        let value = json!({ "a": ["x", "y", "x"], "b": [1] });
        assert_eq!(names(&value, "a").unwrap(), ["x", "y"]);
        assert!(names(&value, "b").is_err());
        assert!(names(&value, "c").unwrap().is_empty());
    }
}
