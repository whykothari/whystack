use crate::edit::{
    CLAUDE_MARKETPLACE, CODEX_MARKETPLACE, check_name, key_list, make_dir, mode_name_free,
    mode_path, no_links, parse, plugin_name_free, save, source_of, stack_lock, text_of, toml_array,
    tool_plugins, top_file, with_list, with_plugin, yaml_quote,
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
type Written = Vec<(PathBuf, Option<String>)>;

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

pub(crate) fn plugin_id(id: &str) -> bool {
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
    let gap = if lists.mcp.is_empty() && lists.plugins.is_empty() {
        ""
    } else {
        "\n"
    };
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
         {mcp}{gap}{plugins}\
         \n\
         # [network]\n\
         # allow = []   # domains that agent shell commands can reach\n"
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

fn role_files(
    stack: &Path,
    role: &str,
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
    let source = source_of("roles", &format!("{role}/{name}"));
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
    let sub = role != name;
    let config = if sub {
        sub_role_config(role, name, lists)
    } else {
        mode_config(name, lists)
    };
    let mut files = vec![
        (format!("roles/{role}/{name}/plugin.json"), pretty(&plugin)),
        (mode_path(role, name), config),
    ];
    if !sub {
        files.push((
            format!("{SKILLS}/{name}/SKILL.md"),
            format!(
                "---\nname: {name}\ndescription: {}\n---\n\n# {name}\n\nWrite the shared rules of this role here. Name its sub-roles, and when to use each one.\n",
                yaml_quote(description)
            ),
        ));
    } else if !stack.join(SKILLS).join(name).join("SKILL.md").is_file() {
        files.push((
            format!("{SKILLS}/{name}/SKILL.md"),
            format!(
                "---\nname: {name}\ndescription: {}\ndisable-model-invocation: true\n---\n\n# {name}\n\nWrite what this sub-role does that the {role} role does not.\n",
                yaml_quote(description)
            ),
        ));
        files.push((
            format!("{SKILLS}/{name}/agents/openai.yaml"),
            "policy:\n  allow_implicit_invocation: false\n".to_string(),
        ));
    }
    files.push((
        CLAUDE_MARKETPLACE.to_string(),
        with_plugin(&claude_text, &claude)?,
    ));
    files.push((
        CODEX_MARKETPLACE.to_string(),
        with_plugin(&codex_text, &codex)?,
    ));
    Ok(files)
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
    let mut lists = Lists {
        inherit,
        skills,
        mcp,
        plugins,
    };
    let role = if parent.is_empty() {
        if stack.join(SKILLS).join(name).exists() {
            return Err(format!("{SKILLS}/ already has a skill named {name}"));
        }
        name
    } else {
        check_name(parent)?;
        if parent == "core" {
            return Err("core is the base of every mode, so it has no sub-roles".to_string());
        }
        let text = fs::read_to_string(stack.join(mode_path(parent, parent)))
            .map_err(|_| format!("no role named {parent}"))?;
        let union = |key: &str, picked: Vec<String>| {
            let mut out = crate::shelf::names_in(&text, key);
            for item in picked {
                if !out.contains(&item) {
                    out.push(item);
                }
            }
            out
        };
        lists.inherit = union("inherit", lists.inherit);
        lists.skills = union("skills", lists.skills);
        lists.mcp = union("mcp", lists.mcp);
        parent
    };
    let mut files = role_files(&stack, role, name, description, &lists)?;
    files.extend(server_files);
    let deps = !lists.inherit.is_empty();
    let dirs = [
        stack.join("roles").join(role).join(name),
        stack.join("roles").join(role),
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

fn role_server_plan(stack: &Path, value: &Value) -> Result<(Files, Vec<String>, Files), String> {
    let role = text_of(value, "role")?;
    check_name(role)?;
    let mode = value["mode"].as_str().unwrap_or(role);
    check_name(mode)?;
    let (mut files, added, secrets) = server_files(stack, value)?;
    let path = mode_path(role, mode);
    let text =
        fs::read_to_string(stack.join(&path)).map_err(|e| format!("cannot read {path}: {e}"))?;
    let (mut list, _) = key_list(&text, "mcp")?;
    let before = list.len();
    for item in value["names"].as_array().into_iter().flatten() {
        let name = item.as_str().ok_or("names must be a list of names")?;
        check_name(name)?;
        if !stack.join(MCP).join(format!("{name}.json")).is_file() {
            return Err(format!("{MCP}/ has no entry named {name}"));
        }
        if !list.iter().any(|n| n == name) {
            list.push(name.to_string());
        }
    }
    list.extend(added);
    if list.len() == before {
        return Err("there is no new server to add".to_string());
    }
    files.push((path, with_list(&text, "mcp", &list)?));
    Ok((files, list, secrets))
}

fn write_files(stack: &Path, files: &Files) -> (Written, Result<(), String>) {
    let mut written = Vec::new();
    for (path, text) in files {
        let full = stack.join(path);
        let old = fs::read_to_string(&full).ok();
        let step = full
            .parent()
            .map_or(Ok(()), make_dir)
            .and_then(|()| save(&full, path, text));
        if let Err(e) = step {
            return (written, Err(e));
        }
        written.push((full, old));
    }
    (written, Ok(()))
}

fn keep_secrets(secrets: &Files) -> Vec<String> {
    secrets
        .iter()
        .filter(|(account, secret)| crate::keychain::set(SECRETS, account, secret).is_err())
        .map(|(account, _)| format!("cannot keep the secret {account} in the Keychain"))
        .collect()
}

pub fn role_servers_json(body: &str) -> Result<String, String> {
    let value = parse(body)?;
    let lock = stack_lock()?;
    let stack = stack()?;
    let (files, list, secrets) = role_server_plan(&stack, &value)?;
    let (written, result) = write_files(&stack, &files);
    if let Err(e) = result {
        undo(written, &[]);
        return Err(format!("{e}. The page put the stack back as it was"));
    }
    drop(lock);
    let warnings = keep_secrets(&secrets);
    Ok(json!({ "ok": true, "names": list, "warnings": warnings }).to_string())
}

fn undo(written: Written, dirs: &[PathBuf]) {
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
    let (written, mut result) = write_files(&stack, &plan.files);
    if result.is_ok() && plan.deps {
        result = cli_ok(crate::repo::whystack_held(&lock, &["deps"]));
    }
    if let Err(e) = result {
        undo(written, &plan.dirs);
        return Err(format!("{e}. The page put the stack back as it was"));
    }
    let mut warnings = Vec::new();
    if let Err(e) = cli_ok(crate::repo::whystack_held(&lock, &["refresh", &plan.name])) {
        warnings.push(format!("whystack refresh {} failed: {e}", plan.name));
    }
    drop(lock);
    warnings.extend(keep_secrets(&plan.secrets));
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
        for text in [mode_config("x", &lists), sub_role_config("r", "x", &lists)] {
            let table: toml::Table = toml::from_str(&text).unwrap();
            assert_eq!(table["inherit"].as_array().unwrap().len(), 1, "{text}");
            assert_eq!(table["skills"].as_array().unwrap().len(), 2);
            assert_eq!(table["mcp"][0].as_str(), Some("notion"));
            assert_eq!(table["plugins"][0].as_str(), Some("canva@canva-skills"));
        }
    }

    #[test]
    fn adds_new_and_shelf_servers_to_a_mode() {
        let dir = std::env::temp_dir().join(format!("whystack-roleservers-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("roles/design/design")).unwrap();
        fs::create_dir_all(dir.join("mcp-registry")).unwrap();
        fs::write(
            dir.join("roles/design/design/design.toml"),
            "mcp = [\"old\"]\n",
        )
        .unwrap();
        fs::write(dir.join("mcp-registry/notion.json"), "{}").unwrap();
        let url = json!({ "type": "streamable-http", "url": "https://example.com/mcp" });
        let body = json!({
            "role": "design",
            "names": ["notion", "notion"],
            "servers": [{ "name": "docs", "definition": url, "secrets": { "TOKEN": "s3cr3t" } }],
        });
        let (files, list, secrets) = role_server_plan(&dir, &body).unwrap();
        assert_eq!(list, ["old", "notion", "docs"]);
        assert_eq!(files[0].0, "mcp-registry/docs.json");
        assert_eq!(files[1].0, "roles/design/design/design.toml");
        assert!(files[1].1.contains("docs"));
        assert_eq!(secrets, [("docs/TOKEN".to_string(), "s3cr3t".to_string())]);
        assert!(role_server_plan(&dir, &json!({ "role": "design" })).is_err());
        assert!(role_server_plan(&dir, &json!({ "role": "design", "names": ["pr"] })).is_err());
        assert!(
            role_server_plan(&dir, &json!({ "role": "design", "names": ["../notion"] })).is_err()
        );
        let taken =
            json!({ "role": "design", "servers": [{ "name": "notion", "definition": url }] });
        assert!(role_server_plan(&dir, &taken).is_err());
        assert!(role_server_plan(&dir, &json!({ "role": "none", "names": ["notion"] })).is_err());
        let _ = fs::remove_dir_all(&dir);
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
