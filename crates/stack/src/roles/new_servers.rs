use super::mode_name_free_in;
use super::new_mode_files::Files;
use crate::mcp_servers::{MCP_SCHEMA, server_ok};
use crate::plugins::{PLUGIN_SCHEMA, market_entry, source_of};
use crate::registry::PLUGINS;
use crate::stack_files::{check_name, text_of};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

pub type CopyServer<'a> = &'a dyn Fn(&str) -> Result<Value, String>;

#[derive(Default)]
pub struct NewServers {
    pub names: Vec<String>,
    pub files: Files,
    pub entries: Vec<(String, String)>,
    pub secrets: Files,
}

impl NewServers {
    pub fn dirs(&self, stack: &Path) -> Vec<PathBuf> {
        self.names.iter().map(|name| stack.join(PLUGINS).join(name)).collect()
    }
}

fn plugin_server(name: &str, definition: &Value) -> Result<Value, String> {
    let mut server = definition.clone();
    if !server.is_object() {
        return Err(format!("the server {name} has no definition"));
    }
    if server["type"].is_null() {
        server["type"] = json!(if server["command"].is_string() { "stdio" } else { "streamable-http" });
    } else if server["type"] == "http" {
        server["type"] = json!("streamable-http");
    }
    if !server_ok(name, &server) {
        return Err(format!(
            "{name} cannot be a plugin. A plugin server needs a command from PATH, such as npx, or an https address. A server inside an app stays where the app put it"
        ));
    }
    Ok(server)
}

fn secrets_of(name: &str, server: &Value, text: &str, out: &mut Files) -> Result<(), String> {
    for (key, secret) in server["secrets"].as_object().into_iter().flatten() {
        let secret = secret.as_str().unwrap_or_default();
        if secret.is_empty() {
            continue;
        }
        if text.contains(secret) {
            return Err(format!("the definition of {name} holds the value of {key}; write ${{{key}}} there"));
        }
        out.push((format!("{name}/{key}"), secret.to_string()));
    }
    Ok(())
}

pub fn tool_servers(stack: &Path, value: &Value, copy: CopyServer) -> Result<(Files, Files), String> {
    let tool = text_of(value, "tool")?;
    check_name(tool)?;
    let path = format!("{PLUGINS}/{tool}/mcp.json");
    let old = std::fs::read_to_string(stack.join(&path)).map_err(|e| format!("cannot read {path}: {e}"))?;
    let mut file: Value = serde_json::from_str(&old).map_err(|e| format!("{path} is not valid JSON: {e}"))?;
    let mut secrets = Files::new();
    put_servers(&mut file, tool, value, copy, &mut secrets)?;
    let text = serde_json::to_string_pretty(&file).unwrap_or_default() + "\n";
    Ok((vec![(path, text)], secrets))
}

pub fn put_servers(
    file: &mut Value,
    tool: &str,
    value: &Value,
    copy: CopyServer,
    secrets: &mut Files,
) -> Result<(), String> {
    for server in value["servers"].as_array().into_iter().flatten() {
        let name = text_of(server, "name")?;
        check_name(name)?;
        if !file["mcpServers"].is_object() {
            file["mcpServers"] = json!({});
        }
        if file["mcpServers"].get(name).is_some() {
            return Err(format!("{tool} already has a server named {name}"));
        }
        let copied = if server["installed"] == true { Some(copy(name)?) } else { None };
        let definition = plugin_server(name, copied.as_ref().unwrap_or(&server["definition"]))?;
        secrets_of(name, server, &definition.to_string(), secrets)?;
        file["mcpServers"][name] = definition;
    }
    Ok(())
}

pub fn new_servers(stack: &Path, value: &Value, copy: CopyServer) -> Result<NewServers, String> {
    let pretty = |v: &Value| serde_json::to_string_pretty(v).unwrap_or_default() + "\n";
    let mut out = NewServers::default();
    for server in value["servers"].as_array().into_iter().flatten() {
        let name = text_of(server, "name")?;
        check_name(name)?;
        mode_name_free_in(stack, name)?;
        if stack.join(PLUGINS).join(name).exists() || out.names.iter().any(|n| n == name) {
            return Err(format!("{PLUGINS}/ already has a plugin named {name}"));
        }
        let copied = if server["installed"] == true { Some(copy(name)?) } else { None };
        let definition = plugin_server(name, copied.as_ref().unwrap_or(&server["definition"]))?;
        let text = pretty(&json!({ "$schema": MCP_SCHEMA, "mcpServers": { name: definition } }));
        secrets_of(name, server, &text, &mut out.secrets)?;
        let description = format!("The {name} MCP server.");
        let plugin = json!({
            "$schema": PLUGIN_SCHEMA,
            "name": name, "version": "0.1.0", "description": description,
            "extensions": { "com.whykothari.whystack": { "plugin-type": "tool" } },
        });
        out.files.push((format!("{PLUGINS}/{name}/plugin.json"), pretty(&plugin)));
        out.files.push((format!("{PLUGINS}/{name}/mcp.json"), text));
        out.entries.push(market_entry(name, &source_of(PLUGINS, name), &description, true));
        out.names.push(name.to_string());
    }
    Ok(out)
}
