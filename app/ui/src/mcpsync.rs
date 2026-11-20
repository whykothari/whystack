//! MCP servers that you turn on and off per agent, for the servers of your user.
//! A server can come from Claude, from Codex, or from the stack. The page turns it on in one agent through
//! that agent's own CLI, and turns it off the same way. The page keeps a copy of each server that it saw, so a
//! server that is off in every agent stays on the list. The copy stays on this computer and never reaches the page.

use crate::mac::state_dir;
use crate::providers::{find_bin, run_capped_all};
use crate::setup::{home, stack};
use serde_json::{Map, Value, json};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::Duration;

/// The agents whose servers the page can turn on and off.
pub const AGENTS: [&str; 2] = ["claude", "codex"];

const TOGGLE_LIMIT: Duration = Duration::from_secs(30);

/// The agent and server pairs that the last list showed with a switch. A toggle works only for one of them,
/// so no other text reaches a CLI as a server name.
static SWITCHES: Mutex<Option<HashSet<(String, String)>>> = Mutex::new(None);

/// The last Codex settings, from `codex mcp list --json`, so the page does not run it twice.
static CODEX: Mutex<Option<Vec<Value>>> = Mutex::new(None);

pub fn keep_codex(list: Vec<Value>) {
    *CODEX.lock().unwrap_or_else(|p| p.into_inner()) = Some(list);
}

/// A server in one shape for all sources. stdio: command, args, env. http or sse: url, headers.
/// `envVars` and `cwd` come only from Codex.
type Server = Map<String, Value>;

fn from_claude(value: &Value) -> Option<Server> {
    let mut out = Map::new();
    if let Some(command) = value["command"].as_str() {
        out.insert("type".into(), json!("stdio"));
        out.insert("command".into(), json!(command));
        out.insert("args".into(), value["args"].clone());
        out.insert("env".into(), value["env"].clone());
    } else {
        let url = value["url"].as_str()?;
        let kind = match value["type"].as_str() {
            Some("sse") => "sse",
            Some("ws") => return None,
            _ => "http",
        };
        out.insert("type".into(), json!(kind));
        out.insert("url".into(), json!(url));
        out.insert("headers".into(), value["headers"].clone());
    }
    Some(out)
}

fn from_codex(server: &Value) -> Option<Server> {
    let t = &server["transport"];
    let mut out = Map::new();
    match t["type"].as_str()? {
        "stdio" => {
            out.insert("type".into(), json!("stdio"));
            out.insert("command".into(), t["command"].clone());
            out.insert("args".into(), t["args"].clone());
            out.insert("env".into(), t["env"].clone());
            out.insert("envVars".into(), t["env_vars"].clone());
            out.insert("cwd".into(), t["cwd"].clone());
        }
        _ => {
            out.insert("type".into(), json!("http"));
            out.insert("url".into(), t["url"].clone());
            out.insert("headers".into(), t["http_headers"].clone());
            out.insert(
                "bearerTokenEnvVar".into(),
                t["bearer_token_env_var"].clone(),
            );
            out.insert("envHeaders".into(), t["env_http_headers"].clone());
        }
    }
    Some(out)
}

/// A stack server, in the Agent Plugins shape: stdio, or streamable-http.
fn from_stack(value: &Value) -> Option<Server> {
    match value["type"].as_str() {
        Some("stdio") => from_claude(value),
        Some("streamable-http") => {
            let mut out = Map::new();
            out.insert("type".into(), json!("http"));
            out.insert("url".into(), json!(value["url"].as_str()?));
            out.insert("headers".into(), value["headers"].clone());
            Some(out)
        }
        _ => None,
    }
}

fn non_empty(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

/// Settings that only the agent it came from can give: a start folder or variables from the Codex process, or
/// an input that VS Code asks you for.
fn codex_only(server: &Server) -> Option<&'static str> {
    if Value::Object(server.clone())
        .to_string()
        .contains("${input:")
    {
        return Some("it asks VS Code for an input");
    }
    if server.get("cwd").is_some_and(non_empty) {
        return Some("it starts in a folder of the Codex app");
    }
    if server.get("envVars").is_some_and(non_empty)
        || server.get("envHeaders").is_some_and(non_empty)
    {
        return Some("it reads variables from the Codex process");
    }
    None
}

/// The JSON for `claude mcp add-json`.
fn to_claude(server: &Server) -> Result<Value, String> {
    if let Some(why) = codex_only(server) {
        return Err(format!("Claude cannot run it: {why}"));
    }
    let get = |key: &str| server.get(key).cloned().unwrap_or(Value::Null);
    let mut out = Map::new();
    match server.get("type").and_then(Value::as_str) {
        Some("stdio") => {
            out.insert("type".into(), json!("stdio"));
            out.insert("command".into(), get("command"));
            for key in ["args", "env"] {
                if non_empty(&get(key)) {
                    out.insert(key.into(), get(key));
                }
            }
        }
        Some(kind @ ("http" | "sse")) => {
            out.insert("type".into(), json!(kind));
            out.insert("url".into(), get("url"));
            let mut headers = get("headers").as_object().cloned().unwrap_or_default();
            // Claude reads ${VAR} in a header, so a Codex bearer token variable keeps working.
            if let Some(var) = server.get("bearerTokenEnvVar").and_then(Value::as_str) {
                headers.insert("Authorization".into(), json!(format!("Bearer ${{{var}}}")));
            }
            if !headers.is_empty() {
                out.insert("headers".into(), Value::Object(headers));
            }
        }
        _ => return Err("the page does not know this kind of server".into()),
    }
    Ok(Value::Object(out))
}

/// The arguments for `codex mcp add`.
fn to_codex(name: &str, server: &Server) -> Result<Vec<String>, String> {
    if let Some(why) = codex_only(server) {
        return Err(format!("the page cannot copy it: {why}"));
    }
    let mut args = vec!["mcp".to_string(), "add".to_string(), name.to_string()];
    match server.get("type").and_then(Value::as_str) {
        Some("stdio") => {
            let command = server
                .get("command")
                .and_then(Value::as_str)
                .ok_or("it has no command")?;
            if let Some(env) = server.get("env").and_then(Value::as_object) {
                for (key, value) in env {
                    let value = value.as_str().ok_or("an env value is not text")?;
                    // Claude reads ${VAR} in env, Codex does not. Such a value cannot be copied as it is.
                    if value.contains("${") {
                        return Err(format!("Codex cannot read the variable in env {key}"));
                    }
                    args.push("--env".into());
                    args.push(format!("{key}={value}"));
                }
            }
            args.push("--".into());
            args.push(command.to_string());
            for arg in server
                .get("args")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                args.push(arg.as_str().ok_or("an argument is not text")?.to_string());
            }
        }
        Some("http") => {
            let url = server
                .get("url")
                .and_then(Value::as_str)
                .ok_or("it has no URL")?;
            args.push("--url".into());
            args.push(url.to_string());
            let headers = server
                .get("headers")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            let mut token = server
                .get("bearerTokenEnvVar")
                .and_then(Value::as_str)
                .map(str::to_string);
            for (key, value) in &headers {
                // "Bearer ${VAR}" becomes a bearer token variable. Codex add has no option for other headers.
                let var = value
                    .as_str()
                    .and_then(|v| v.strip_prefix("Bearer ${"))
                    .and_then(|v| v.strip_suffix('}'));
                match var {
                    Some(var) if key.eq_ignore_ascii_case("authorization") => {
                        token = Some(var.to_string())
                    }
                    _ => return Err(format!("codex mcp add cannot set the header {key}")),
                }
            }
            if let Some(var) = token {
                args.push("--bearer-token-env-var".into());
                args.push(var);
            }
        }
        Some("sse") => return Err("Codex has no SSE servers".into()),
        _ => return Err("the page does not know this kind of server".into()),
    }
    Ok(args)
}

/// The agents whose settings the page only reads. Their servers can be copied into Claude and Codex.
const READ_ONLY: [&str; 3] = ["vscode", "cursor", "copilot"];

/// The servers of your user that each agent keeps in its own settings. Claude: the user scope of ~/.claude.json.
/// Codex: the last `codex mcp list --json`. VS Code, Cursor, and Copilot: their settings files.
fn own(agent: &str, home: &Path) -> Map<String, Value> {
    let mut out = Map::new();
    match agent {
        "vscode" | "cursor" | "copilot" => {
            let (files, key) = crate::mcp::config_files(agent, home, home);
            for file in files {
                let text = fs::read_to_string(&file).unwrap_or_default();
                let value: Value =
                    serde_json::from_str(&crate::mcp::strict_json(&text)).unwrap_or(Value::Null);
                for (name, server) in value[key].as_object().into_iter().flatten() {
                    if let Some(server) = from_claude(server) {
                        out.insert(name.clone(), Value::Object(server));
                    }
                }
            }
        }
        "claude" => {
            let text = fs::read_to_string(home.join(".claude.json")).unwrap_or_default();
            let value: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            for (name, server) in value["mcpServers"].as_object().into_iter().flatten() {
                if let Some(server) = from_claude(server) {
                    out.insert(name.clone(), Value::Object(server));
                }
            }
        }
        "codex" => {
            let list = CODEX
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .clone()
                .unwrap_or_default();
            for entry in list {
                if let (Some(name), Some(mut server)) = (entry["name"].as_str(), from_codex(&entry))
                {
                    server.insert("enabled".into(), json!(entry["enabled"] != false));
                    out.insert(name.to_string(), Value::Object(server));
                }
            }
        }
        _ => {}
    }
    out
}

/// Every server in the stack, with the file it comes from, such as "roles/core".
fn stack_servers() -> Vec<(String, Server, String)> {
    let Ok(root) = stack() else { return Vec::new() };
    let mut out = Vec::new();
    for group in ["roles", "tools"] {
        let Ok(dirs) = fs::read_dir(root.join(group)) else {
            continue;
        };
        let mut dirs: Vec<PathBuf> = dirs.flatten().map(|d| d.path()).collect();
        dirs.sort();
        for dir in dirs {
            let text = fs::read_to_string(dir.join("mcp.json")).unwrap_or_default();
            let value: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            let from = format!(
                "{group}/{}",
                dir.file_name().unwrap_or_default().to_string_lossy()
            );
            for (name, server) in value["mcpServers"].as_object().into_iter().flatten() {
                if let Some(server) = from_stack(server) {
                    out.push((name.clone(), server, from.clone()));
                }
            }
        }
    }
    out
}

fn catalog_file() -> Result<PathBuf, String> {
    Ok(state_dir()?.join("mcp-servers.json"))
}

/// The saved copy of each server per agent: {"claude": {name: server}, "codex": {...}}.
fn catalog() -> Map<String, Value> {
    catalog_file()
        .ok()
        .and_then(|f| fs::read_to_string(f).ok())
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

/// Saves the copy. It can hold env values, so only you can read the file.
fn save_catalog(all: &Map<String, Value>) {
    let Ok(file) = catalog_file() else { return };
    if let Some(dir) = file.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let temp = file.with_extension("json.new");
    if fs::write(&temp, Value::Object(all.clone()).to_string()).is_err() {
        return;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&temp, fs::Permissions::from_mode(0o600));
    }
    let _ = fs::rename(&temp, &file);
}

/// The server to turn on in `agent`: its own last copy first, then the stack, then the copy of another agent.
fn source_for(
    agent: &str,
    name: &str,
    all: &Map<String, Value>,
    stacked: &[(String, Server, String)],
) -> Option<Server> {
    let saved = |a: &str| {
        all.get(a)
            .and_then(|m| m.get(name))
            .and_then(Value::as_object)
            .cloned()
    };
    saved(agent)
        .or_else(|| {
            stacked
                .iter()
                .find(|(n, _, _)| n == name)
                .map(|(_, s, _)| s.clone())
        })
        .or_else(|| {
            AGENTS
                .iter()
                .chain(&READ_ONLY)
                .filter(|a| **a != agent)
                .find_map(|a| saved(a))
        })
}

/// Whether the page can turn this server on in `agent`, and why not.
fn can_add(agent: &str, name: &str, server: &Server) -> Result<(), String> {
    match agent {
        "claude" => to_claude(server).map(|_| ()),
        _ => to_codex(name, server).map(|_| ()),
    }
}

/// Adds the switches to the rows of the user page. Each agent in `present` gets a switch on each server that
/// it keeps in its own settings, and an off switch on each server that it lacks but can get.
/// `servers` holds one row per server name, with one entry per agent.
pub fn add_switches(servers: &mut Vec<(String, Map<String, Value>)>, present: &[&str]) {
    let Some(home) = home() else { return };
    let mut all = catalog();
    let stacked = stack_servers();
    // The servers of the tool plugins that each agent has added. The plugin switches on the Tools page turn
    // them on and off, so they get no switch here. Codex lists them with its own servers, by server name.
    let plugin_servers = |agent: &str| -> HashSet<String> {
        let tools = crate::toolplugins::added_tools(agent);
        stacked
            .iter()
            .filter(|(_, _, from)| {
                from.strip_prefix("tools/")
                    .is_some_and(|t| tools.contains(t))
            })
            .map(|(name, _, _)| name.clone())
            .collect()
    };
    let codex_plugins = plugin_servers("codex");
    let claude_tools = crate::toolplugins::added_tools("claude");
    let mut owned: Vec<(&str, Map<String, Value>)> = Vec::new();
    for agent in AGENTS.iter().filter(|a| present.contains(a)) {
        let mut mine = own(agent, &home);
        if *agent == "codex" {
            mine.retain(|name, _| !codex_plugins.contains(name));
        }
        let saved = all.entry(agent.to_string()).or_insert_with(|| json!({}));
        if let Some(saved) = saved.as_object_mut() {
            for (name, server) in &mine {
                saved.insert(name.clone(), server.clone());
            }
        }
        owned.push((agent, mine));
    }
    // The servers of the agents with no CLI to add one are copies to take from. Each read replaces them.
    for agent in READ_ONLY {
        all.insert(agent.to_string(), Value::Object(own(agent, &home)));
    }
    save_catalog(&all);
    // Every server that the page knows: the rows, the saved copies, and the stack.
    let mut names: Vec<String> = servers.iter().map(|(n, _)| n.clone()).collect();
    for agent in AGENTS.iter().chain(&READ_ONLY) {
        names.extend(
            all.get(*agent)
                .and_then(Value::as_object)
                .into_iter()
                .flat_map(|m| m.keys().cloned()),
        );
    }
    names.extend(stacked.iter().map(|(n, _, _)| n.clone()));
    let mut switches = HashSet::new();
    for name in names {
        if !servers.iter().any(|(n, _)| *n == name) {
            servers.push((name.clone(), Map::new()));
        }
        let row = &mut servers
            .iter_mut()
            .find(|(n, _)| *n == name)
            .expect("the row was added")
            .1;
        let in_stack = stacked.iter().find(|(n, _, _)| *n == name);
        if let Some((_, _, from)) = in_stack {
            row.insert("stack".into(), json!(from));
        }
        // Claude names a plugin server "plugin:<plugin>:<server>".
        let claude_plugin = name
            .strip_prefix("plugin:")
            .and_then(|rest| rest.split_once(':'))
            .map(|(tool, _)| tool)
            .filter(|tool| claude_tools.contains(*tool));
        if let Some(tool) = claude_plugin {
            row.insert("stack".into(), json!(format!("tools/{tool}")));
        }
        for (agent, mine) in &owned {
            let plugin = match *agent {
                "claude" => claude_plugin.is_some(),
                _ => codex_plugins.contains(&name),
            };
            if plugin {
                if let Some(cell) = row.get_mut(*agent).and_then(Value::as_object_mut) {
                    cell.insert("plugin".into(), json!(true));
                }
                continue;
            }
            let cell = row
                .entry(agent.to_string())
                .or_insert_with(|| json!({ "state": "off", "remote": false }));
            if let Some(server) = mine.get(&name).and_then(Value::as_object) {
                // A Codex server that is off in its settings shows off, and turns on through `codex mcp add`.
                let on = server.get("enabled") != Some(&json!(false));
                cell["switch"] = json!(true);
                cell["on"] = json!(on);
                if !on {
                    match can_add(agent, &name, server) {
                        Ok(()) => {}
                        Err(why) => {
                            cell["switch"] = json!(false);
                            cell["why"] = json!(why);
                        }
                    }
                }
                switches.insert((agent.to_string(), name.clone()));
                continue;
            }
            if cell["state"] != "off" {
                // The agent lists it, but not in its own settings: a plugin, a connector, or a project server.
                continue;
            }
            cell["on"] = json!(false);
            if in_stack.is_some() {
                // A stack tool reaches an agent as a plugin, so the page adds no copy of its server.
                cell["copy"] = json!(false);
                continue;
            }
            match source_for(agent, &name, &all, &stacked).map(|s| can_add(agent, &name, &s)) {
                Some(Ok(())) => {
                    cell["switch"] = json!(true);
                    switches.insert((agent.to_string(), name.clone()));
                }
                Some(Err(why)) => cell["why"] = json!(why),
                None => {
                    cell["why"] = json!("the page has no copy of it");
                    // The Tools page leaves out such a cell, as it says nothing about the server.
                    cell["copy"] = json!(false);
                }
            }
        }
    }
    match_connectors(servers, &stacked, &owned, &mut switches);
    servers.sort_by(|a, b| a.0.cmp(&b.0));
    *SWITCHES.lock().unwrap_or_else(|p| p.into_inner()) = Some(switches);
}

/// A claude.ai connector has a name of its own, such as "claude.ai Figma", so the page matches it to a stack
/// server by its URL. The connector row then belongs to the stack tool, and the stack server gets no Claude
/// switch, because a second copy of the same server would only add the same tools twice.
fn match_connectors(
    servers: &mut [(String, Map<String, Value>)],
    stacked: &[(String, Server, String)],
    owned: &[(&str, Map<String, Value>)],
    switches: &mut HashSet<(String, String)>,
) {
    let urls: Vec<(&str, String, &str)> = stacked
        .iter()
        .filter_map(|(name, server, from)| {
            let url = server.get("url").and_then(Value::as_str)?;
            Some((name.as_str(), crate::mcp::bare_url(url), from.as_str()))
        })
        .collect();
    let claude_urls: Vec<(String, String)> = servers
        .iter()
        .filter_map(|(name, row)| {
            let url = row.get("claude")?.get("url")?.as_str()?;
            Some((name.clone(), url.to_string()))
        })
        .collect();
    let claude_owns = |name: &str| {
        owned
            .iter()
            .any(|(agent, mine)| *agent == "claude" && mine.contains_key(name))
    };
    for (name, row) in servers.iter_mut() {
        let Some((stack_name, url, from)) = urls
            .iter()
            .find(|(n, u, _)| n != name && claude_urls.iter().any(|(c, cu)| c == name && cu == u))
            .or_else(|| urls.iter().find(|(n, _, _)| n == name))
        else {
            continue;
        };
        if stack_name != name {
            // The connector row of a stack server.
            row.entry("stack").or_insert_with(|| json!(from));
            continue;
        }
        let other = claude_urls.iter().find(|(c, cu)| c != name && cu == url);
        let Some((other, _)) = other else { continue };
        if claude_owns(name) {
            continue;
        }
        let off = row
            .get_mut("claude")
            .and_then(Value::as_object_mut)
            .filter(|cell| cell.get("on") == Some(&json!(false)));
        if let Some(cell) = off {
            cell.insert("switch".into(), json!(false));
            cell.insert("why".into(), json!(format!("Claude has it as {other}")));
            switches.remove(&("claude".to_string(), name.clone()));
        }
    }
}

/// Turns one server on or off in one agent, through that agent's CLI. Its output can hold env values, so the
/// page gets only whether it worked.
pub fn toggle_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    if value["dir"] != "~" {
        return Err("the page turns servers on and off only for your user".into());
    }
    let agent = value["agent"]
        .as_str()
        .ok_or("agent is missing")?
        .to_string();
    let name = value["name"].as_str().ok_or("name is missing")?.to_string();
    let on = value["on"].as_bool().ok_or("on is missing")?;
    if !AGENTS.contains(&agent.as_str()) {
        return Err(format!(
            "the page cannot turn servers on and off in {agent}"
        ));
    }
    let listed = SWITCHES
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .as_ref()
        .is_some_and(|s| s.contains(&(agent.clone(), name.clone())));
    if name.starts_with('-') || !listed {
        return Err(format!(
            "{agent} has no switch for {name} here; check again first"
        ));
    }
    let bin =
        find_bin(&agent).ok_or_else(|| format!("cannot find the {agent} CLI on this computer"))?;
    let home = home().ok_or("cannot find your home folder")?;
    let args: Vec<String> = if on {
        let all = catalog();
        let server = source_for(&agent, &name, &all, &stack_servers())
            .ok_or("the page has no copy of this server")?;
        if agent == "claude" {
            let json = to_claude(&server)?;
            vec![
                "mcp".into(),
                "add-json".into(),
                "--scope".into(),
                "user".into(),
                name.clone(),
                json.to_string(),
            ]
        } else {
            to_codex(&name, &server)?
        }
    } else if agent == "claude" {
        vec![
            "mcp".into(),
            "remove".into(),
            "--scope".into(),
            "user".into(),
            name.clone(),
        ]
    } else {
        vec!["mcp".into(), "remove".into(), name.clone()]
    };
    let mut command = Command::new(bin);
    command.current_dir(&home).args(&args);
    let (ok, _) = run_capped_all(&mut command, TOGGLE_LIMIT)?;
    if !ok {
        return Err(format!(
            "{agent} mcp {} {name} failed",
            if on { "add" } else { "remove" }
        ));
    }
    Ok(json!({ "ok": true }).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server(value: Value) -> Server {
        value.as_object().cloned().unwrap()
    }

    #[test]
    fn copies_stdio_both_ways() {
        let claude = from_claude(&json!({ "command": "npx", "args": ["-y", "@shopify/dev-mcp@latest"], "env": { "A": "1" } })).unwrap();
        assert_eq!(
            to_codex("shop", &claude).unwrap(),
            [
                "mcp",
                "add",
                "shop",
                "--env",
                "A=1",
                "--",
                "npx",
                "-y",
                "@shopify/dev-mcp@latest"
            ]
        );
        let codex = from_codex(&json!({ "transport": { "type": "stdio", "command": "uvx", "args": ["blender-mcp"], "env": null, "env_vars": [], "cwd": null } })).unwrap();
        assert_eq!(
            to_claude(&codex).unwrap(),
            json!({ "type": "stdio", "command": "uvx", "args": ["blender-mcp"] })
        );
    }

    #[test]
    fn copies_http_with_a_token_variable() {
        let codex = from_codex(&json!({ "transport": { "type": "streamable_http", "url": "https://a.example/mcp", "bearer_token_env_var": "TOKEN" } })).unwrap();
        let claude = to_claude(&codex).unwrap();
        assert_eq!(claude["headers"]["Authorization"], "Bearer ${TOKEN}");
        let back = from_claude(&claude).unwrap();
        assert_eq!(
            to_codex("a", &back).unwrap(),
            [
                "mcp",
                "add",
                "a",
                "--url",
                "https://a.example/mcp",
                "--bearer-token-env-var",
                "TOKEN"
            ]
        );
        let stacked =
            from_stack(&json!({ "type": "streamable-http", "url": "https://b.example/mcp" }))
                .unwrap();
        assert_eq!(
            to_claude(&stacked).unwrap(),
            json!({ "type": "http", "url": "https://b.example/mcp" })
        );
    }

    #[test]
    fn matches_a_connector_to_its_stack_tool() {
        let stacked = vec![(
            "figma".to_string(),
            server(json!({ "type": "http", "url": "https://mcp.figma.com/mcp/" })),
            "tools/figma".to_string(),
        )];
        let mut servers = vec![
            (
                "claude.ai Figma".to_string(),
                server(
                    json!({ "claude": { "state": "needs_login", "url": "https://mcp.figma.com/mcp" } }),
                ),
            ),
            (
                "figma".to_string(),
                server(json!({ "claude": { "state": "off", "on": false, "switch": true } })),
            ),
        ];
        let mut switches = HashSet::from([("claude".to_string(), "figma".to_string())]);
        match_connectors(&mut servers, &stacked, &[], &mut switches);
        assert_eq!(servers[0].1["stack"], "tools/figma");
        assert_eq!(servers[1].1["claude"]["switch"], false);
        assert_eq!(
            servers[1].1["claude"]["why"],
            "Claude has it as claude.ai Figma"
        );
        assert!(switches.is_empty());
    }

    #[test]
    fn refuses_what_cannot_copy() {
        let app = server(json!({ "type": "stdio", "command": "x", "cwd": "." }));
        assert!(to_claude(&app).is_err());
        let vars = server(json!({ "type": "stdio", "command": "x", "envVars": ["HOME"] }));
        assert!(to_codex("x", &vars).is_err());
        let header = server(
            json!({ "type": "http", "url": "https://a.example", "headers": { "X-Key": "1" } }),
        );
        assert!(to_codex("x", &header).is_err());
        let sse = server(json!({ "type": "sse", "url": "https://a.example" }));
        assert!(to_codex("x", &sse).is_err());
        let expand = server(json!({ "type": "stdio", "command": "x", "env": { "K": "${K}" } }));
        assert!(to_codex("x", &expand).is_err());
        let input =
            server(json!({ "type": "stdio", "command": "x", "env": { "K": "${input:key}" } }));
        assert!(to_claude(&input).is_err());
    }
}
