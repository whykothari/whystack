use crate::edit::{
    CLAUDE_MARKETPLACE, CODEX_MARKETPLACE, check_name, make_dir, mode_name_free, no_links, parse,
    plugin_name_free, save, source_of, stack_lock, text_of, toml_array, tool_plugins, top_file,
    with_plugin, yaml_quote,
};
use crate::setup::stack;
use crate::shelf::SKILLS;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

const MCP: &str = "mcp-registry";
const MAX_DESCRIPTION: usize = 120;
pub const SECRETS: &str = "whystack-mcp-registry";

#[derive(Default)]
pub struct Lists {
    pub inherit: Vec<String>,
    pub skills: Vec<String>,
    pub mcp: Vec<String>,
    pub plugins: Vec<String>,
}

type Files = Vec<(String, String)>;

struct Plan {
    name: String,
    role: String,
    files: Vec<(String, String)>,
    dirs: Vec<PathBuf>,
    secrets: Vec<(String, String)>,
    deps: bool,
}

fn names(value: &Value, key: &str) -> Result<Vec<String>, String> {
    let bad = || format!("{key} must be a list of names");
    let list = match &value[key] {
        Value::Null => return Ok(Vec::new()),
        Value::Array(items) => items
            .iter()
            .map(|v| v.as_str().map(str::to_string).ok_or_else(bad))
            .collect::<Result<Vec<_>, _>>()?,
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

fn plugin_id(id: &str) -> bool {
    let part = |p: &str| {
        !p.is_empty()
            && p.chars()
                .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
    };
    id.split_once('@')
        .is_some_and(|(name, market)| part(name) && part(market))
}

fn list_line(key: &str, list: &[String], empty: &str, about: &str) -> String {
    if list.is_empty() {
        format!("{empty}\n")
    } else {
        format!("# {about}\n{key} = {}\n", toml_array(list, true))
    }
}

pub fn mode_config(name: &str, lists: &Lists) -> String {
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
    let gap = if lists.mcp.is_empty() && lists.plugins.is_empty() {
        ""
    } else {
        "\n"
    };
    format!(
        "# The {name} mode. whystack mode {name} applies it to a project.\n\
         # A profile in config/<profile>.toml overrides this file. Lists replace, except inherit, skills, and mcp, which add up.\n\
         \n\
         # The plugins that this mode turns on with the role: tools, and other roles or sub-roles.\n\
         # whystack writes them as the dependencies of the role in .claude-plugin/marketplace.json.\n\
         inherit = {inherit}\n\
         \n\
         # The skills of this mode, by name in skills-registry/. whystack copies them into the role plugin.\n\
         skills = {skills}\n\
         \n\
         {mcp}{gap}{plugins}\
         \n\
         # [network]\n\
         # allow = []   # domains that agent shell commands can reach\n"
    )
}

pub fn profile_config(role: &str, name: &str, lists: &Lists) -> String {
    let skills = toml_array(&lists.skills, true);
    let inherit = if lists.inherit.is_empty() {
        String::new()
    } else {
        format!(
            "# More plugins for this profile: tools, and other roles or sub-roles.\ninherit = {}\n\n",
            toml_array(&lists.inherit, true)
        )
    };
    let mcp = list_line(
        "mcp",
        &lists.mcp,
        "# mcp = []     # more MCP servers for this profile, by name in mcp-registry/",
        "More MCP servers for this profile, by name in mcp-registry/.",
    );
    let plugins = list_line(
        "plugins",
        &lists.plugins,
        &format!("# plugins = [] # a part of the plugins in config/{role}.toml"),
        &format!("A part of the plugins in config/{role}.toml."),
    );
    format!(
        "# The {name} profile of the {role} mode. whystack mode {name} applies it to a project.\n\
         # It overrides config/{role}.toml. Lists replace, except inherit, skills, and mcp, which add up.\n\
         \n\
         {inherit}\
         # The skills of this mode, by name in skills-registry/. whystack copies them into the role plugin.\n\
         skills = {skills}\n\
         \n\
         {mcp}{plugins}"
    )
}

fn role_files(
    name: &str,
    description: &str,
    lists: &Lists,
) -> Result<Vec<(String, String)>, String> {
    let pretty = |v: &Value| serde_json::to_string_pretty(v).unwrap_or_default() + "\n";
    let plugin = json!({
        "$schema": "https://agent-plugins.org/schemas/1.0.0/plugin.schema.json",
        "name": name, "version": "0.1.0", "description": description,
        "extensions": { "com.whykothari.whystack": { "plugin-type": "role" } },
    });
    let quote = |t: &str| Value::String(t.to_string());
    let source = source_of("roles", name);
    let claude = format!(
        "    {{\n      \"name\": {},\n      \"source\": {},\n      \"description\": {},\n      \"strict\": false\n    }}",
        quote(name),
        quote(&source),
        quote(description)
    );
    let codex = format!(
        "    {{\n      \"name\": {},\n      \"source\": {{\n        \"source\": \"local\",\n        \"path\": {}\n      }},\n      \"policy\": {{\n        \"installation\": \"AVAILABLE\",\n        \"authentication\": \"ON_INSTALL\"\n      }},\n      \"category\": \"Productivity\"\n    }}",
        quote(name),
        quote(&source)
    );
    let (_, claude_text) = top_file(CLAUDE_MARKETPLACE)?;
    let (_, codex_text) = top_file(CODEX_MARKETPLACE)?;
    Ok(vec![
        (format!("roles/{name}/plugin.json"), pretty(&plugin)),
        (
            format!("roles/{name}/config/{name}.toml"),
            mode_config(name, lists),
        ),
        (
            format!("{SKILLS}/{name}/SKILL.md"),
            format!(
                "---\nname: {name}\ndescription: {}\n---\n\n# {name}\n\nWrite the shared rules of this mode here. Name its profiles, and when to use each one.\n",
                yaml_quote(description)
            ),
        ),
        (
            CLAUDE_MARKETPLACE.to_string(),
            with_plugin(&claude_text, &claude)?,
        ),
        (
            CODEX_MARKETPLACE.to_string(),
            with_plugin(&codex_text, &codex)?,
        ),
    ])
}

fn sub_role_files(
    stack: &Path,
    role: &str,
    name: &str,
    description: &str,
    lists: &Lists,
) -> Vec<(String, String)> {
    let mut files = vec![(
        format!("roles/{role}/config/{name}.toml"),
        profile_config(role, name, lists),
    )];
    if !stack.join(SKILLS).join(name).join("SKILL.md").is_file() {
        files.push((
            format!("{SKILLS}/{name}/SKILL.md"),
            format!(
                "---\nname: {name}\ndescription: {}\ndisable-model-invocation: true\n---\n\n# {name}\n\nWrite what this profile does that the {role} mode does not.\n",
                yaml_quote(description)
            ),
        ));
        files.push((
            format!("{SKILLS}/{name}/agents/openai.yaml"),
            "policy:\n  allow_implicit_invocation: false\n".to_string(),
        ));
    }
    files
}

fn server_files(stack: &Path, value: &Value) -> Result<(Files, Vec<String>, Files), String> {
    let mut files = Vec::new();
    let mut added = Vec::new();
    let mut secrets = Vec::new();
    for server in value["servers"].as_array().into_iter().flatten() {
        let name = text_of(server, "name")?;
        check_name(name)?;
        let copied = if server["installed"] == true {
            Some(crate::mcpsync::stack_copy(name)?)
        } else {
            None
        };
        let definition = copied
            .as_ref()
            .unwrap_or(&server["definition"])
            .as_object()
            .ok_or_else(|| format!("the server {name} has no definition"))?;
        let path = format!("{MCP}/{name}.json");
        if stack.join(&path).exists() || added.iter().any(|n| n == name) {
            return Err(format!("{MCP}/ already has a server named {name}"));
        }
        let text = serde_json::to_string_pretty(&json!({ "mcpServers": { name: definition } }))
            .unwrap_or_default()
            + "\n";
        for (key, secret) in server["secrets"].as_object().into_iter().flatten() {
            let secret = secret.as_str().unwrap_or_default();
            if secret.is_empty() {
                continue;
            }
            if text.contains(secret) {
                return Err(format!(
                    "the definition of {name} holds the value of {key}; write ${{{key}}} there"
                ));
            }
            secrets.push((format!("{name}/{key}"), secret.to_string()));
        }
        files.push((path, text));
        added.push(name.to_string());
    }
    Ok((files, added, secrets))
}

fn plan(value: &Value) -> Result<Plan, String> {
    let name = text_of(value, "name")?.trim();
    check_name(name)?;
    let description = text_of(value, "description")?.trim();
    if description.is_empty() || description.contains('\n') {
        return Err("give a description of one line".to_string());
    }
    if description.chars().count() > MAX_DESCRIPTION {
        return Err(format!(
            "keep the description to {MAX_DESCRIPTION} characters"
        ));
    }
    let stack = stack()?;
    if !crate::shelf::on(&stack) {
        return Err(format!("a new mode needs {SKILLS}/ in the stack"));
    }
    mode_name_free(name)?;
    plugin_name_free(name)?;
    let parent = value["parent"].as_str().unwrap_or_default().trim();
    let inherit = names(value, "inherit")?;
    let tools = tool_plugins()?;
    if let Some(bad) = inherit.iter().find(|t| !tools.contains(t)) {
        return Err(format!("{bad} is not a tool plugin in the marketplace"));
    }
    let plugins = names(value, "plugins")?;
    if let Some(bad) = plugins.iter().find(|p| !plugin_id(p)) {
        return Err(format!("{bad} is not a plugin id; use name@marketplace"));
    }
    let mut skills = vec![name.to_string()];
    for skill in names(value, "skills")? {
        if !stack.join(SKILLS).join(&skill).join("SKILL.md").is_file() {
            return Err(format!("{SKILLS}/ has no skill named {skill}"));
        }
        if !skills.contains(&skill) {
            skills.push(skill);
        }
    }
    let (server_files, added, secrets) = server_files(&stack, value)?;
    let mut mcp = names(value, "mcp")?;
    for server in &mcp {
        if !added.contains(server) && !stack.join(MCP).join(format!("{server}.json")).is_file() {
            return Err(format!("{MCP}/ has no server named {server}"));
        }
    }
    for server in added {
        if !mcp.contains(&server) {
            mcp.push(server);
        }
    }
    let lists = Lists {
        inherit,
        skills,
        mcp,
        plugins,
    };
    let (role, mut files, deps) = if parent.is_empty() {
        if stack.join(SKILLS).join(name).exists() {
            return Err(format!("{SKILLS}/ already has a skill named {name}"));
        }
        let deps = !lists.inherit.is_empty();
        (name, role_files(name, description, &lists)?, deps)
    } else {
        check_name(parent)?;
        if parent == "core" {
            return Err("core is the base of every mode, so it has no sub-roles".to_string());
        }
        let config = stack
            .join("roles")
            .join(parent)
            .join("config")
            .join(format!("{parent}.toml"));
        let text = fs::read_to_string(&config).map_err(|_| format!("no role named {parent}"))?;
        let allowed = crate::shelf::names_in(&text, "plugins");
        if let Some(bad) = lists.plugins.iter().find(|p| !allowed.contains(p)) {
            return Err(format!(
                "{bad} is not in the plugins of {parent}; a sub-role can turn on only a part of them"
            ));
        }
        (
            parent,
            sub_role_files(&stack, parent, name, description, &lists),
            false,
        )
    };
    files.extend(server_files);
    let dirs = [
        stack.join("roles").join(name),
        stack.join(SKILLS).join(name),
    ]
    .into_iter()
    .filter(|d| !d.exists())
    .collect();
    Ok(Plan {
        name: name.to_string(),
        role: role.to_string(),
        files,
        dirs,
        secrets,
        deps,
    })
}

fn undo(written: Vec<(PathBuf, Option<String>)>, dirs: &[PathBuf]) {
    for (full, old) in written.into_iter().rev() {
        let _ = match old {
            Some(text) => crate::atomic::write(&full, text, None),
            None => fs::remove_file(&full),
        };
    }
    for dir in dirs {
        if dir.is_dir() && no_links(dir).is_ok() {
            let _ = fs::remove_dir_all(dir);
        }
    }
}

fn cli_ok(out: Result<String, String>) -> Result<(), String> {
    let out: Value = serde_json::from_str(&out?).map_err(|e| e.to_string())?;
    if out["ok"] == true {
        Ok(())
    } else {
        Err(out["output"]
            .as_str()
            .unwrap_or("whystack failed")
            .trim()
            .to_string())
    }
}

pub fn mode_json(body: &str) -> Result<String, String> {
    let value = parse(body)?;
    let lock = stack_lock()?;
    let plan = plan(&value)?;
    let stack = stack()?;
    if value["dry"] == true {
        let files: Vec<Value> = plan
            .files
            .iter()
            .map(|(path, text)| {
                let before = fs::read_to_string(stack.join(path)).ok();
                json!({ "path": path, "new": before.is_none(), "before": before.unwrap_or_default(), "after": text })
            })
            .collect();
        return Ok(json!({ "files": files, "role": plan.role }).to_string());
    }
    let mut written = Vec::new();
    let mut result = Ok(());
    for (path, text) in &plan.files {
        let full = stack.join(path);
        let old = fs::read_to_string(&full).ok();
        let step = full
            .parent()
            .map_or(Ok(()), make_dir)
            .and_then(|()| save(&full, path, text));
        if let Err(e) = step {
            result = Err(e);
            break;
        }
        written.push((full, old));
    }
    if result.is_ok() && plan.deps {
        result = cli_ok(crate::repo::whystack_held(&lock, &["deps"]));
    }
    if let Err(e) = result {
        undo(written, &plan.dirs);
        return Err(format!("{e}. The page put the stack back as it was"));
    }
    let mut warnings = Vec::new();
    if let Err(e) = cli_ok(crate::repo::whystack_held(&lock, &["refresh", &plan.role])) {
        warnings.push(format!("whystack refresh {} failed: {e}", plan.role));
    }
    drop(lock);
    for (account, secret) in &plan.secrets {
        if crate::keychain::set(SECRETS, account, secret).is_err() {
            warnings.push(format!("cannot keep the secret {account} in the Keychain"));
        }
    }
    Ok(
        json!({ "ok": true, "mode": plan.name, "role": plan.role, "warnings": warnings })
            .to_string(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_the_old_config_when_the_lists_are_empty() {
        let lists = Lists {
            skills: vec!["x".into()],
            ..Lists::default()
        };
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
        for text in [mode_config("x", &lists), profile_config("r", "x", &lists)] {
            let table: toml::Table = toml::from_str(&text).unwrap();
            assert_eq!(table["inherit"].as_array().unwrap().len(), 1, "{text}");
            assert_eq!(table["skills"].as_array().unwrap().len(), 2);
            assert_eq!(table["mcp"][0].as_str(), Some("notion"));
            assert_eq!(table["plugins"][0].as_str(), Some("canva@canva-skills"));
        }
    }

    #[test]
    fn checks_plugin_ids() {
        assert!(plugin_id("canva@canva-skills"));
        assert!(!plugin_id("canva"));
        assert!(!plugin_id("@x"));
        assert!(!plugin_id("a@b c"));
    }

    #[test]
    fn reads_name_lists_once_each() {
        let value = json!({ "a": ["x", "y", "x"], "b": [1] });
        assert_eq!(names(&value, "a").unwrap(), ["x", "y"]);
        assert!(names(&value, "b").is_err());
        assert!(names(&value, "c").unwrap().is_empty());
    }
}
