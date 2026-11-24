//! MCP servers that you turn on and off per agent, for the servers of your user.
//! A server can come from Claude, from Codex, or from the stack. The page turns it on in one agent through
//! that agent's own CLI, and turns it off the same way. The page keeps a copy of each server that it saw, so a
//! server that is off in every agent stays on the list. The copy stays on this computer and never reaches the page.
//! The copy keeps the names of headers and env keys, but not their values: those go in the Keychain.

use crate::mac::state_dir;
use crate::providers::{find_bin, run_capped_all};
use crate::setup::{home, stack};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
#[cfg(not(test))]
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// The agents whose servers the page can turn on and off.
pub const AGENTS: [&str; 2] = ["claude", "codex"];

const TOGGLE_LIMIT: Duration = Duration::from_secs(30);

/// The agent and server pairs that the last list showed with a switch. A toggle works only for one of them,
/// so no other text reaches a CLI as a server name.
static SWITCHES: Mutex<Option<HashSet<(String, String)>>> = Mutex::new(None);

/// The last Codex settings, from `codex mcp list --json`, so the page does not run it twice.
static CODEX: Mutex<Option<Vec<Value>>> = Mutex::new(None);

/// The Keychain service of the secret values of saved servers. Each item's account is "<agent>/<server>".
const SECRETS: &str = "whystack-ui-mcp-secrets";

/// The secrets that this run saved in the Keychain, so a list does not run `security` for each server each time.
static STORED: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

/// Set when a save to the Keychain failed in this run.
/// Held by each change to the saved copies and to the agent settings, so two tabs that change servers at
/// once cannot drop each other's change.
static TOGGLE: Mutex<()> = Mutex::new(());

#[cfg(not(test))]
static NO_KEYCHAIN: AtomicBool = AtomicBool::new(false);

// Each test runs in its own thread, so a test that turns the Keychain off does not turn it off for another.
#[cfg(test)]
thread_local! {
    static NO_KEYCHAIN_TEST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn keychain_off() -> bool {
    #[cfg(test)]
    return NO_KEYCHAIN_TEST.with(|c| c.get());
    #[cfg(not(test))]
    NO_KEYCHAIN.load(Ordering::Relaxed)
}

fn set_keychain_off(off: bool) {
    #[cfg(test)]
    NO_KEYCHAIN_TEST.with(|c| c.set(off));
    #[cfg(not(test))]
    NO_KEYCHAIN.store(off, Ordering::Relaxed);
}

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

/// A Claude server with its whole definition, such as its oauth settings, so turning it on again restores it.
fn from_claude_own(value: &Value) -> Option<Server> {
    let mut out = from_claude(value)?;
    out.insert("definition".into(), value.clone());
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
    // A server that Claude had gets its own definition back, with every key that Claude keeps.
    if let Some(definition) = server.get("definition").filter(|d| d.is_object()) {
        return Ok(definition.clone());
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
                if let Some(server) = from_claude_own(server) {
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
            // A linked folder can lead out of the stack, so only a plain file in the stack is read.
            let file = dir.join("mcp.json");
            if !crate::repo::is_plain_file(&root, &file) {
                continue;
            }
            let text = fs::read_to_string(&file).unwrap_or_default();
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
/// The saved copies. Only a missing file starts empty. A file that cannot be read or parsed stops the caller, so
/// a refresh never saves an empty list over copies that it could not read.
fn catalog() -> Result<Map<String, Value>, String> {
    let file = catalog_file()?;
    let text = match fs::read_to_string(&file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Map::new()),
        Err(e) => return Err(format!("cannot read the saved copies of MCP servers: {e}")),
    };
    match serde_json::from_str::<Value>(&text) {
        Ok(Value::Object(all)) => Ok(all),
        _ => Err("the saved copies of MCP servers are not valid JSON, so the page changes nothing; fix or remove the file mcp-servers.json in the whystack state folder".into()),
    }
}

/// The secret values of a server: each header and env value that is text and not a ${VAR}, by field, and the
/// whole argument list and a URL with a query. The copy keeps each header and env key with an empty value, no
/// arguments, and the URL without its query. A server that Claude had also has them in its definition.
fn take_secrets(server: &mut Server) -> Map<String, Value> {
    let mut found = Map::new();
    let mut take = |map: &mut Map<String, Value>| {
        for field in ["headers", "env"] {
            let Some(values) = map.get_mut(field).and_then(Value::as_object_mut) else {
                continue;
            };
            for (key, value) in values.iter_mut() {
                let Some(text) = value
                    .as_str()
                    .filter(|t| !t.is_empty() && !only_reference(t))
                else {
                    continue;
                };
                let entry = found.entry(field).or_insert_with(|| json!({}));
                entry[key] = json!(text);
                *value = json!("");
            }
        }
        // Claude runs headersHelper to make the headers, and it can hold a key inline, so it is a secret whole.
        if let Some(helper) = map
            .get_mut("headersHelper")
            .filter(|h| h.as_str().is_some_and(|t| !t.is_empty()))
        {
            found.insert("headersHelper".into(), helper.clone());
            *helper = json!("");
        }
        // An argument such as --api-key x can hold a secret, and the page cannot tell which one does.
        if let Some(args) = map
            .get_mut("args")
            .filter(|a| a.as_array().is_some_and(|a| !a.is_empty()))
        {
            found.insert("args".into(), args.clone());
            *args = json!([]);
        }
        // A URL can hold one in its query (?key=x), its user-info (user:password@), or its path
        // (/mcp/<token>). A URL with any of them, or with a path that is not a plain one such as /mcp, goes
        // whole to the Keychain, and the copy keeps its scheme and host, which is all that the page reads from it.
        if let Some(url) = map.get_mut("url")
            && let Some(text) = url.as_str().map(str::to_string)
        {
            let kept = crate::mcp::disk_url(&text);
            if kept != text {
                found.insert("url".into(), json!(text));
                *url = json!(kept);
            }
        }
        // The URL of the OAuth server can hold a key the same way. It goes to the Keychain as a key of oauth,
        // and the copy keeps its disk form.
        if let Some(meta) = map
            .get_mut("oauth")
            .and_then(Value::as_object_mut)
            .and_then(|o| o.get_mut("authServerMetadataUrl"))
            && let Some(text) = meta.as_str().map(str::to_string)
        {
            let kept = crate::mcp::disk_url(&text);
            if kept != text {
                found.insert("oauth".into(), json!({ "authServerMetadataUrl": text }));
                *meta = json!(kept);
            }
        }
    };
    take(server);
    if let Some(definition) = server.get_mut("definition").and_then(Value::as_object_mut) {
        take(definition);
    }
    found
}

/// True for a header or env value that is only a reference, such as ${TOKEN}, Bearer ${TOKEN}, or
/// ${input:key}, with no literal text that could be a secret. Any other value goes to the Keychain.
fn only_reference(text: &str) -> bool {
    let inner = text
        .strip_prefix("Bearer ")
        .unwrap_or(text)
        .strip_prefix("${")
        .and_then(|rest| rest.strip_suffix('}'));
    let plain = |name: &str| {
        name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    // ${input:x} asks for the value in the editor. A fallback such as ${KEY:-text} holds text, so it is a secret.
    inner.is_some_and(|name| match name.strip_prefix("input:") {
        Some(id) => {
            !id.is_empty()
                && id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c))
        }
        None => plain(name),
    })
}

/// The copy of a server to save: its secrets go to the Keychain, and the copy says which keys had one.
/// "kept": false says that no Keychain took them, so turning the server on again needs them added by hand.
fn redact(agent: &str, name: &str, mut server: Server, before: Option<&Value>) -> Server {
    let original = server.clone();
    let mut found = take_secrets(&mut server);
    let account = format!("{agent}/{name}");
    // A copy that is already redacted has its old secrets in the Keychain. A secret found in it now, such as a
    // value that an older page left on disk, joins that item: the item never loses a field that the copy marks.
    // If the old item cannot be read or the joined one cannot be saved, the copy stays as it was, with the new
    // secret still in it, so the next read tries again and the secret is never lost.
    let old_marks = server.get("secrets").cloned();
    if let Some(marks) = old_marks.as_ref().filter(|_| !found.is_empty()) {
        if server.get("kept") != Some(&json!(true)) || keychain_off() {
            return original;
        }
        let cached = STORED
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .as_ref()
            .and_then(|s| s.get(&account).cloned());
        let Some(old) = cached
            .or_else(|| crate::keychain::get(SECRETS, &account))
            .and_then(|text| serde_json::from_str::<Map<String, Value>>(&text).ok())
        else {
            return original;
        };
        let new_marks = marks_of(&found);
        let merged = join_secrets(old, std::mem::take(&mut found));
        let text = Value::Object(merged).to_string();
        if let Err(e) = crate::keychain::set(SECRETS, &account, &text) {
            if e == crate::keychain::SetError::Failed {
                set_keychain_off(true);
            }
            return original;
        }
        let mut all = marks.as_object().cloned().unwrap_or_default();
        merge_marks(&mut all, &new_marks);
        STORED
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get_or_insert_with(HashMap::new)
            .insert(account, text);
        server.insert("secrets".into(), Value::Object(all));
        server.insert("kept".into(), json!(true));
        return server;
    }
    if found.is_empty() {
        // A copy that is already redacted keeps its marks. A live server with no secrets drops an old item.
        if !server.contains_key("secrets")
            && before.is_some_and(|b| b.get("kept") == Some(&json!(true)))
        {
            crate::keychain::delete(SECRETS, &account);
            if let Some(stored) = STORED.lock().unwrap_or_else(|p| p.into_inner()).as_mut() {
                stored.remove(&account);
            }
        }
        return server;
    }
    let mut names = marks_of(&found);
    if let Some(marks) = old_marks.as_ref().and_then(Value::as_object) {
        let mut all = marks.clone();
        merge_marks(&mut all, &names);
        names = all;
    }
    let secret = Value::Object(found).to_string();
    let mut stored = STORED.lock().unwrap_or_else(|p| p.into_inner());
    let stored = stored.get_or_insert_with(HashMap::new);
    // After one failed save, this read tries no more, so a locked Keychain does not hold up each server.
    let mut too_long = false;
    let kept = stored.get(&account) == Some(&secret)
        || (!keychain_off()
            && match crate::keychain::set(SECRETS, &account, &secret) {
                Ok(()) => {
                    stored.insert(account, secret);
                    true
                }
                Err(crate::keychain::SetError::TooLong) => {
                    too_long = true;
                    false
                }
                Err(crate::keychain::SetError::Failed) => {
                    set_keychain_off(true);
                    false
                }
            });
    server.insert("secrets".into(), Value::Object(names));
    server.insert("kept".into(), json!(kept));
    if too_long {
        // The page says why it kept no copy: the Keychain works, but these secrets are too long for it.
        server.insert(
            "keptWhy".into(),
            json!("its secrets are too long for one Keychain item"),
        );
    }
    server
}

/// redact for a copy in the catalogue, such as one of a server that is off. That copy can be the only place
/// that holds a secret, so when no Keychain takes it, the copy stays exactly as it was for the next read.
fn redact_stored(agent: &str, name: &str, copy: Server) -> Server {
    let out = redact(agent, name, copy.clone(), None);
    if out.get("kept") == Some(&json!(false)) && !copy.contains_key("secrets") {
        return copy;
    }
    out
}

/// The old secrets of a Keychain item with the newly found ones joined in. A key list gains keys, and a field
/// that is a secret as a whole takes the new value.
fn join_secrets(mut old: Map<String, Value>, found: Map<String, Value>) -> Map<String, Value> {
    for (field, value) in found {
        match (old.get_mut(&field).and_then(Value::as_object_mut), value) {
            (Some(slot), Value::Object(values)) => slot.extend(values),
            (_, value) => {
                old.insert(field, value);
            }
        }
    }
    old
}

/// The marks of found secrets: true for a field that is a secret as a whole, such as the arguments or the URL,
/// else the list of its secret keys.
fn marks_of(found: &Map<String, Value>) -> Map<String, Value> {
    found
        .iter()
        .map(|(field, values)| match values.as_object() {
            Some(m) => (field.clone(), json!(m.keys().collect::<Vec<_>>())),
            None => (field.clone(), json!(true)),
        })
        .collect()
}

/// Adds the marks in `new` to `all`. A whole field stays whole, and key lists join.
fn merge_marks(all: &mut Map<String, Value>, new: &Map<String, Value>) {
    for (field, mark) in new {
        let joined = match (all.get(field), mark) {
            (Some(Value::Bool(true)), _) | (_, Value::Bool(true)) => json!(true),
            (Some(Value::Array(a)), Value::Array(b)) => {
                let mut keys = a.clone();
                keys.extend(b.iter().filter(|k| !a.contains(k)).cloned());
                Value::Array(keys)
            }
            _ => mark.clone(),
        };
        all.insert(field.clone(), joined);
    }
}

/// A saved copy with its secret values back from the Keychain, ready to add. `from` is the agent it came from.
fn restore(from: &str, name: &str, mut server: Server) -> Result<Server, String> {
    let Some(names) = server.remove("secrets") else {
        return Ok(server);
    };
    let kept = server.remove("kept") == Some(json!(true));
    server.remove("keptWhy");
    let lost = || {
        format!(
            "the page kept no copy of the secrets of {name}, such as its headers, env values, or arguments; add it again in {from}"
        )
    };
    if !kept {
        return Err(lost());
    }
    let values: Value = crate::keychain::get(SECRETS, &format!("{from}/{name}"))
        .and_then(|text| serde_json::from_str(&text).ok())
        .ok_or_else(lost)?;
    // Each marked secret must be in the item, or Claude would get the server with an empty value.
    let missing = names
        .as_object()
        .into_iter()
        .flatten()
        .find_map(|(field, keys)| {
            if keys == &json!(true) {
                return values.get(field).is_none().then(|| field.clone());
            }
            keys.as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .find(|k| values[field.as_str()].get(*k).is_none())
                .map(|k| format!("{field} {k}"))
        });
    if let Some(what) = missing {
        return Err(format!(
            "the Keychain item of {name} lacks its secret {what}, so the page does not turn it on; add it again in {from}"
        ));
    }
    let fill = |map: &mut Map<String, Value>| {
        for (field, keys) in names.as_object().into_iter().flatten() {
            if keys == &json!(true) {
                if let (Some(value), Some(slot)) = (values.get(field), map.get_mut(field)) {
                    *slot = value.clone();
                }
                continue;
            }
            for key in keys
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                let (Some(value), Some(slot)) = (
                    values[field.as_str()].get(key),
                    map.get_mut(field).and_then(|f| f.get_mut(key)),
                ) else {
                    continue;
                };
                *slot = value.clone();
            }
        }
    };
    fill(&mut server);
    if let Some(definition) = server.get_mut("definition").and_then(Value::as_object_mut) {
        fill(definition);
    }
    Ok(server)
}

/// Whether the Keychain holds now the secrets of the live definition, with the same values, read from the
/// Keychain itself and not the cache. A different or missing value is written again once and read back.
/// A live server with no secrets needs nothing.
fn keychain_holds(agent: &str, name: &str, live: &Server) -> bool {
    let want = take_secrets(&mut live.clone());
    if want.is_empty() {
        return true;
    }
    let account = format!("{agent}/{name}");
    let read = || {
        crate::keychain::get(SECRETS, &account)
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
    };
    if read().is_some_and(|item| holds(&item, &want)) {
        return true;
    }
    let mut item = read()
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    item = join_secrets(item, want.clone());
    crate::keychain::set(SECRETS, &account, &Value::Object(item).to_string()).is_ok()
        && read().is_some_and(|item| holds(&item, &want))
}

/// Whether a Keychain item has each value of `want`, the same: each key of headers and env, and each whole field.
fn holds(item: &Value, want: &Map<String, Value>) -> bool {
    want.iter().all(|(field, value)| match value.as_object() {
        Some(values) => values
            .iter()
            .all(|(k, v)| item[field.as_str()].get(k) == Some(v)),
        None => item.get(field) == Some(value),
    })
}

/// A saved copy whose secrets no Keychain took.
fn lost_secrets(server: &Server) -> bool {
    server.contains_key("secrets") && server.get("kept") != Some(&json!(true))
}

/// A server that a desktop app runs and adds to each agent itself, such as Pencil or Rhino: a URL on this
/// computer, or a command inside an app. Such a server stays the app's, so the page offers no copy of it.
fn app_managed(server: &Server) -> bool {
    let local = server
        .get("url")
        .and_then(Value::as_str)
        .is_some_and(|url| is_local_host(&url_host(url)));
    let in_app = server
        .get("command")
        .and_then(Value::as_str)
        .is_some_and(|command| {
            let user_apps = home().map(|h| h.join("Applications").display().to_string() + "/");
            command.starts_with("/Applications/")
                || command.contains(".app/Contents/")
                || user_apps.is_some_and(|dir| command.starts_with(&dir))
        });
    local || in_app
}

/// The host of a URL, lowercase, with no port, user, or IPv6 brackets.
fn url_host(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let host = match host.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or(""),
        None => host.split(':').next().unwrap_or(""),
    };
    host.to_ascii_lowercase()
}

fn is_local_host(host: &str) -> bool {
    host == "localhost"
        || host.ends_with(".localhost")
        || host == "::1"
        || host == "0.0.0.0"
        || host.starts_with("127.")
}

/// Saves the copy. It holds no secret values, and only you can read the file.
/// True when the copy is on disk. The page offers no off switch without it.
fn save_catalog(all: &Map<String, Value>) -> bool {
    let Ok(file) = catalog_file() else {
        return false;
    };
    if let Some(dir) = file.parent() {
        let _ = fs::create_dir_all(dir);
    }
    crate::atomic::write(&file, Value::Object(all.clone()).to_string(), Some(0o600)).is_ok()
}

/// Why the page offers no off switch for a server that an agent has, if it cannot add the server back from
/// its saved copy: no copy, a copy with no secrets, a server that the page cannot add to that agent, or a
/// server that an app runs.
fn off_blocker(agent: &str, name: &str, live: &Server, copy: Option<&Value>) -> Option<String> {
    if app_managed(live) {
        return Some("an app on this computer runs it, so turn it off in that app".into());
    }
    // Codex turns a server off with its own enabled key, and keeps the whole table, so nothing is lost.
    if agent == "codex" {
        return None;
    }
    // claude mcp remove also deletes the sign-in that Claude keeps for the server, with the secret of an
    // OAuth client of its own. The page cannot give that back, so it leaves such a server on.
    if may_be_signed_in(live) {
        return Some("Claude may keep a sign-in for it, and claude mcp remove deletes that sign-in, so you would have to sign in again. Remove it with claude mcp remove if you mean to".into());
    }
    if live
        .get("definition")
        .is_some_and(|d| d["oauth"]["clientId"].is_string())
    {
        return Some("it signs in with an OAuth client of its own, and turning it off would delete the client secret that Claude keeps, so remove it with claude mcp remove if you mean to".into());
    }
    let Some(copy) = copy.and_then(Value::as_object) else {
        return Some(
            "the page could not save a copy of it, so it could not turn it on again".into(),
        );
    };
    if app_managed(copy) {
        return Some("an app on this computer runs it, so turn it off in that app".into());
    }
    if let Err(why) = can_add(agent, name, copy) {
        return Some(format!("the page could not turn it on again: {why}"));
    }
    // A server with secrets comes back only through claude mcp add-json on stdin, as the page never puts
    // secrets in arguments. That has to work now, or off would lose the server.
    // On, the page gives the definition on stdin, or in the arguments when argv_risk allows it. Off runs the
    // same check, so the page never turns off a server that it could not turn on again now.
    if let Err(why) = claude_stdin() {
        let risk = match to_claude(copy) {
            Ok(definition) => argv_risk(&definition),
            Err(e) => Some(e),
        };
        if copy.contains_key("secrets") || risk.is_some() {
            return Some(format!(
                "the page could not turn it on again here, as it needs stdin: {why}"
            ));
        }
    }
    None
}

/// The header names, in lowercase, that show a server signs in with a header and not with OAuth. Only
/// Authorization counts: an X-API-Key can be the key of a gateway in front of an OAuth server.
const AUTH_HEADERS: [&str; 1] = ["authorization"];

/// Whether Claude may keep a sign-in for a server: a remote server that does not sign in with a header of its
/// own, such as Authorization or an API key. claude mcp remove deletes that sign-in, also one with a client that
/// registered itself, and the page cannot read it or give it back. Its status says nothing about it.
fn may_be_signed_in(live: &Server) -> bool {
    let remote = matches!(
        live.get("type").and_then(Value::as_str),
        Some("http" | "sse")
    );
    let header_auth = |v: Option<&Value>| {
        v.and_then(Value::as_object).is_some_and(|h| {
            h.keys().any(|k| {
                let k = k.to_ascii_lowercase();
                AUTH_HEADERS.contains(&k.as_str())
            })
        })
    };
    let own_auth = header_auth(live.get("headers"))
        || header_auth(live.get("definition").and_then(|d| d.get("headers")));
    remote && !own_auth
}

/// The first claude version whose mcp add-json reads the JSON from stdin.
const CLAUDE_STDIN: [u64; 3] = [2, 1, 327];

/// Whether claude mcp add-json can read a definition on stdin right now. Claude refuses it inside a Claude
/// Code session, which whystack ui inherits when /whystack starts it, and older versions lack it.
fn claude_stdin() -> Result<(), String> {
    if std::env::var_os("CLAUDECODE").is_some() {
        return Err("whystack ui runs inside a Claude Code session, where Claude does not read a definition on stdin. Start whystack ui from a terminal".into());
    }
    static VERSION: Mutex<Option<Vec<u64>>> = Mutex::new(None);
    let mut cached = VERSION.lock().unwrap_or_else(|p| p.into_inner());
    if cached.is_none() {
        let bin = find_bin("claude").ok_or("cannot find the claude CLI")?;
        let mut command = Command::new(bin);
        command.arg("--version");
        let (_, out) = run_capped_all(&mut command, Duration::from_secs(10))?;
        *cached = Some(claude_version(&out));
    }
    let version = cached.clone().unwrap_or_default();
    if version.as_slice() >= CLAUDE_STDIN.as_slice() {
        Ok(())
    } else {
        Err(format!(
            "claude {} cannot read a definition on stdin; update it to {} or later",
            version
                .iter()
                .map(u64::to_string)
                .collect::<Vec<_>>()
                .join("."),
            CLAUDE_STDIN.map(|n| n.to_string()).join(".")
        ))
    }
}

/// The version numbers in `claude --version`, such as [2, 1, 329] from "2.1.329 (Claude Code)".
fn claude_version(text: &str) -> Vec<u64> {
    text.split_whitespace()
        .next()
        .unwrap_or("")
        .split('.')
        .map_while(|part| part.parse().ok())
        .collect()
}

/// The server to turn on in `agent`: its own last copy first, then the stack, then the copy of another agent.
/// It also gives where the copy came from: an agent, or "stack".
fn source_for(
    agent: &str,
    name: &str,
    all: &Map<String, Value>,
    stacked: &[(String, Server, String)],
) -> Option<(String, Server)> {
    let saved = |a: &str| {
        all.get(a)
            .and_then(|m| m.get(name))
            .and_then(Value::as_object)
            .cloned()
            .map(|s| (a.to_string(), s))
    };
    saved(agent)
        .or_else(|| {
            stacked
                .iter()
                .find(|(n, _, _)| n == name)
                .map(|(_, s, _)| ("stack".to_string(), s.clone()))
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
    }?;
    if lost_secrets(server) {
        return Err(match server.get("keptWhy").and_then(Value::as_str) {
            Some(why) => format!("the page kept no copy of its secrets: {why}"),
            None => "the page kept no copy of its secrets".into(),
        });
    }
    Ok(())
}

/// Adds the switches to the rows of the user page. Each agent in `present` gets a switch on each server that
/// it keeps in its own settings, and an off switch on each server that it lacks but can get.
/// `servers` holds one row per server name, with one entry per agent.
pub fn add_switches(
    servers: &mut Vec<(String, Map<String, Value>)>,
    present: &[&str],
) -> Result<(), String> {
    let Some(home) = home() else { return Ok(()) };
    let lock = TOGGLE.lock().unwrap_or_else(|p| p.into_inner());
    // Each read tries the Keychain again, so a Keychain that you unlocked since takes the secrets now.
    set_keychain_off(false);
    let mut all = catalog()?;
    let stacked = stack_servers();
    // The servers of the tool plugins that each agent has added. The plugin switches on the Tools page turn
    // them on and off, so they get no switch here. Codex lists them with its own servers, by server name.
    // A disabled plugin serves nothing, so only the plugins that are on count.
    let plugin_servers = |agent: &str| -> HashSet<String> {
        let tools = crate::toolplugins::enabled_tools(agent);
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
            // A plugin server and a server of your own can share a name. The server is yours when
            // ~/.codex/config.toml has its table and the live definition is the one in that table.
            let tables = codex_tables(&home);
            mine.retain(|name, server| {
                !codex_plugins.contains(name) || codex_owns(tables.get(name), server)
            });
        }
        let saved = all.entry(agent.to_string()).or_insert_with(|| json!({}));
        if let Some(saved) = saved.as_object_mut() {
            for (name, server) in &mine {
                let Some(server) = server.as_object() else {
                    continue;
                };
                let copy = redact(agent, name, server.clone(), saved.get(name));
                saved.insert(name.clone(), Value::Object(copy));
            }
        }
        owned.push((agent, mine));
    }
    // The servers of the agents with no CLI to add one are copies to take from. Each read replaces them.
    for agent in READ_ONLY {
        let before = all.get(agent).cloned().unwrap_or(Value::Null);
        let copies: Map<String, Value> = own(agent, &home)
            .into_iter()
            .filter_map(|(name, server)| {
                let server = server.as_object()?.clone();
                let copy = redact(agent, &name, server, before.get(&name));
                Some((name, Value::Object(copy)))
            })
            .collect();
        all.insert(agent.to_string(), Value::Object(copies));
    }
    // A copy saved before the page kept secrets apart still has them in the file. They move out now.
    for (agent, copies) in all.iter_mut() {
        for (name, server) in copies.as_object_mut().into_iter().flatten() {
            if let Some(copy) = server.as_object().cloned() {
                *server = Value::Object(redact_stored(agent, name, copy));
            }
        }
    }
    let saved = save_catalog(&all);
    drop(lock);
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
                // A server of your own with the same name is yours, and keeps its switch.
                _ => codex_plugins.contains(&name) && !mine.contains_key(&name),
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
                let blocked = if on {
                    // Claude removes the server, so off is offered only when the saved copy can bring it back.
                    let copy = all.get(*agent).and_then(|m| m.get(&name)).filter(|_| saved);
                    off_blocker(agent, &name, server, copy)
                } else if *agent == "codex" {
                    // Codex turns it on again with its own enabled key.
                    None
                } else {
                    can_add(agent, &name, server).err()
                };
                match blocked {
                    Some(why) => {
                        cell["switch"] = json!(false);
                        cell["why"] = json!(why);
                    }
                    None => {
                        switches.insert((agent.to_string(), name.clone()));
                    }
                }
                continue;
            }
            if cell["state"] != "off" {
                // The agent lists it, but not in its own settings: a plugin, a connector, or a project server.
                continue;
            }
            cell["on"] = json!(false);
            let own_copy = all.get(*agent).and_then(|m| m.get(&name)).is_some();
            if in_stack.is_some() && !own_copy {
                // A stack tool reaches an agent as a plugin, so the page adds no copy of its server. A server
                // of the same name that the agent had itself still comes back from its own copy.
                cell["copy"] = json!(false);
                continue;
            }
            let source = source_for(agent, &name, &all, &stacked);
            if let Some((from, server)) = &source
                && from != agent
                && app_managed(server)
            {
                // The app that runs it adds it to each agent itself.
                cell["why"] = json!(
                    "an app on this computer runs it and adds it to each agent, so turn it on in that app"
                );
                cell["copy"] = json!(false);
                continue;
            }
            match source.map(|(_, s)| can_add(agent, &name, &s)) {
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
    Ok(())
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
            Some((name.as_str(), crate::mcp::endpoint(url), from.as_str()))
        })
        .collect();
    let claude_urls: Vec<(String, String)> = servers
        .iter()
        .filter_map(|(name, row)| {
            // The whole endpoint, as two servers on one host can differ only in the path.
            let url = row.get("claude")?.get("endpoint")?.as_str()?;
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
    crate::connected::require(&agent)?;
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
    let home = home().ok_or("cannot find your home folder")?;
    let _lock = TOGGLE.lock().unwrap_or_else(|p| p.into_inner());
    set_keychain_off(false);
    let all = catalog()?;
    let live = own(&agent, &home);
    let mine = live.get(&name).and_then(Value::as_object);
    if agent == "codex" {
        // Codex keeps its whole table, with its tool lists and timeouts. Off and on change only `enabled`.
        // A server that Codex lacks gets a new table, written there and not through codex mcp add, so its
        // secrets are never in the arguments of a process.
        if let Some(server) = mine {
            if !on && let Some(why) = off_blocker(&agent, &name, server, None) {
                return Err(format!("The page does not turn {name} off: {why}."));
            }
            codex_enable(&home, &name, on)?;
        } else if on {
            let (server, _) = server_to_add(&agent, &name, &all)?;
            codex_add(&home, &name, &server)?;
        } else {
            return Err(format!("Codex has no server named {name}"));
        }
        return Ok(json!({ "ok": true }).to_string());
    }
    let bin =
        find_bin(&agent).ok_or_else(|| format!("cannot find the {agent} CLI on this computer"))?;
    let mut command = Command::new(bin);
    command.current_dir(&home);
    let ok = if on {
        let (server, secret) = server_to_add(&agent, &name, &all)?;
        // The definition goes on stdin, with "-" for the JSON, so its secrets are never in the arguments.
        let json = to_claude(&server)?.to_string();
        command.args(["mcp", "add-json", "--scope", "user", &name, "-"]);
        if run_with_input(&mut command, &json)? {
            true
        } else if secret {
            // Claude refuses JSON on stdin when it runs inside a Claude Code session, as whystack ui does when
            // /whystack starts it. The page never puts secrets in the arguments, which other accounts can see.
            return Err(format!(
                "claude mcp add-json did not take the definition of {name} on stdin. Claude refuses that when whystack ui runs inside a Claude Code session, \
                 and the page never puts its secrets in arguments. Start whystack ui from a terminal, then turn it on again."
            ));
        } else if let Some(why) = argv_risk(&to_claude(&server)?) {
            let why = why.as_str();
            return Err(format!(
                "claude mcp add-json did not take the definition of {name} on stdin, and the page does not put it in arguments, \
                 which other accounts can see, because {why}. Start whystack ui from a terminal, then turn it on again."
            ));
        } else {
            // A definition with no env, no headers, no arguments, and a plain URL can go in the arguments.
            let mut command = Command::new(find_bin(&agent).ok_or("cannot find the claude CLI")?);
            command
                .current_dir(&home)
                .args(["mcp", "add-json", "--scope", "user", &name, &json]);
            run_capped_all(&mut command, TOGGLE_LIMIT)?.0
        }
    } else {
        let Some(server) = mine else {
            return Err(format!(
                "The page does not turn {name} off: Claude does not keep it in your user settings."
            ));
        };
        // The copy that brings it back is the current definition, saved before anything is removed.
        let mut all = all;
        let before = all.get(&agent).and_then(|m| m.get(&name)).cloned();
        let copy = Value::Object(redact(&agent, &name, server.clone(), before.as_ref()));
        all.entry(agent.clone())
            .or_insert_with(|| json!({}))
            .as_object_mut()
            .ok_or("the saved copies are not valid")?
            .insert(name.clone(), copy.clone());
        let saved = save_catalog(&all);
        let blocked = off_blocker(&agent, &name, server, saved.then_some(&copy));
        if let Some(why) = blocked {
            return Err(format!("The page does not turn {name} off: {why}."));
        }
        // The Keychain item can be gone since the page saved it, so it is read back now, past the cache.
        if !keychain_holds(&agent, &name, server) {
            return Err(format!(
                "The page does not turn {name} off: the Keychain does not hold its secrets now, so the page could not turn it on again."
            ));
        }
        command.args(["mcp", "remove", "--scope", "user", &name]);
        run_capped_all(&mut command, TOGGLE_LIMIT)?.0
    };
    if !ok {
        return Err(format!(
            "claude mcp {} {name} failed",
            if on { "add-json" } else { "remove" }
        ));
    }
    Ok(json!({ "ok": true }).to_string())
}

/// Why a Claude definition cannot go in the arguments of a process. A copy saved before the page kept secrets
/// apart has no marks, so the arguments take only a definition with known safe fields: its type, a URL in its
/// disk form, or a command with no arguments. Any other field, such as env, headers, or headersHelper, can hold
/// a secret.
fn argv_risk(definition: &Value) -> Option<String> {
    let Some(fields) = definition.as_object() else {
        return Some("the definition is not an object".into());
    };
    let empty = |v: &Value| match v {
        Value::Object(m) => m.is_empty(),
        Value::Array(a) => a.is_empty(),
        Value::Null => true,
        _ => false,
    };
    for (key, value) in fields {
        match key.as_str() {
            "type" => {}
            "url" => {
                if value.as_str().is_none_or(|u| crate::mcp::disk_url(u) != u) {
                    return Some("its URL can hold a key".into());
                }
            }
            "command" if value.is_string() => {}
            "args" | "env" | "headers" if empty(value) => {}
            other => return Some(format!("it has {other}, which can hold a secret")),
        }
    }
    None
}

/// The server to turn on in `agent`, with its secrets back from the Keychain, and whether it has any.
fn server_to_add(
    agent: &str,
    name: &str,
    all: &Map<String, Value>,
) -> Result<(Server, bool), String> {
    let (from, server) = source_for(agent, name, all, &stack_servers())
        .ok_or("the page has no copy of this server")?;
    if from != agent && app_managed(&server) {
        return Err(format!(
            "an app on this computer runs {name}, so turn it on in that app"
        ));
    }
    let secret = server.contains_key("secrets");
    Ok((restore(&from, name, server)?, secret))
}

/// The most bytes that go on stdin. A pipe takes at least this much at once on macOS and Linux, so the write
/// never waits, also when a process that the command started holds the pipe and reads nothing.
const MAX_STDIN: usize = 16 * 1024;

/// Runs a command with this text on its stdin, for at most TOGGLE_LIMIT. Its output can hold secrets, so
/// only success comes back.
fn run_with_input(command: &mut Command, input: &str) -> Result<bool, String> {
    use std::io::Write;
    if input.len() > MAX_STDIN {
        return Err(format!(
            "the definition is {} bytes, more than the {MAX_STDIN} that the page gives a command on stdin",
            input.len()
        ));
    }
    // The command runs in a process group of its own, and the whole group goes when it ends, so no process
    // that it started keeps the pipe, and the secrets in the writer, alive.
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot start the command: {e}"))?;
    let group = child.id();
    // The input goes in from its own thread, so the time limit covers it. It fits in the pipe, so the write
    // ends at once.
    let start = Instant::now();
    let writer = child.stdin.take().map(|mut stdin| {
        let input = input.to_string();
        std::thread::spawn(move || stdin.write_all(input.as_bytes()))
    });
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                crate::keychain::kill_group(group);
                // A command that closes stdin early, as Claude does when it refuses stdin, breaks the pipe.
                // That is a refusal, not an error: the exit status says it, and the caller can try the
                // arguments for a definition that may go there.
                if let Some(w) = writer {
                    let _ = w.join();
                }
                return Ok(status.success());
            }
            Ok(None) if start.elapsed() < TOGGLE_LIMIT => {
                std::thread::sleep(Duration::from_millis(50))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                crate::keychain::kill_group(group);
                return Err("the command took too long".into());
            }
        }
    }
}

fn codex_config(home: &Path) -> PathBuf {
    home.join(".codex/config.toml")
}

/// Turns a Codex server on or off with its `enabled` key in ~/.codex/config.toml. Every other key stays.
fn codex_enable(home: &Path, name: &str, on: bool) -> Result<(), String> {
    let path = codex_config(home);
    let _lock = crate::toolplugins::config_lock();
    let text = crate::toolplugins::read_config(&path)?;
    let parsed: toml::Table = toml::from_str(&text)
        .map_err(|e| format!("~/.codex/config.toml is not valid TOML: {e}"))?;
    let has = parsed
        .get("mcp_servers")
        .and_then(|t| t.get(name))
        .is_some_and(toml::Value::is_table);
    if !has {
        return Err(format!(
            "Codex keeps {name} outside ~/.codex/config.toml, so the page cannot change it"
        ));
    }
    let value = (!on).then_some(json!(false));
    crate::toolplugins::edit_toml_locked(&path, "mcp_servers", name, "enabled", value)
}

/// The [mcp_servers] tables of ~/.codex/config.toml.
fn codex_tables(home: &Path) -> toml::Table {
    fs::read_to_string(codex_config(home))
        .ok()
        .and_then(|t| toml::from_str::<toml::Table>(&t).ok())
        .and_then(|mut t| t.remove("mcp_servers"))
        .and_then(|v| v.try_into().ok())
        .unwrap_or_default()
}

/// Whether the live Codex server comes from this table of your own: the same URL or the same command.
fn codex_owns(table: Option<&toml::Value>, live: &Value) -> bool {
    let Some(table) = table.and_then(toml::Value::as_table) else {
        return false;
    };
    let same = |key: &str| {
        let mine = table.get(key).and_then(toml::Value::as_str);
        mine.is_some() && mine == live[key].as_str()
    };
    same("url") || same("command")
}

/// The TOML table of a server for ~/.codex/config.toml, from the same checks as `codex mcp add`.
fn codex_table(name: &str, server: &Server) -> Result<String, String> {
    if name.contains(['"', '\\', '\n']) {
        return Err(format!("the page cannot write the name {name}"));
    }
    let args = to_codex(name, server)?;
    let text = |s: &str| Value::String(s.to_string()).to_string();
    let mut lines = vec![format!("[mcp_servers.\"{name}\"]")];
    let mut env = Vec::new();
    let mut rest = args.iter().skip(3);
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--env" => {
                let pair = rest.next().ok_or("an env value is missing")?;
                let (key, value) = pair.split_once('=').ok_or("an env value has no =")?;
                env.push(format!("{} = {}", text(key), text(value)));
            }
            "--url" => lines.push(format!(
                "url = {}",
                text(rest.next().ok_or("the URL is missing")?)
            )),
            "--bearer-token-env-var" => lines.push(format!(
                "bearer_token_env_var = {}",
                text(rest.next().ok_or("the variable is missing")?)
            )),
            "--" => {
                lines.push(format!(
                    "command = {}",
                    text(rest.next().ok_or("the command is missing")?)
                ));
                let list: Vec<String> = rest.by_ref().map(|a| text(a)).collect();
                if !list.is_empty() {
                    lines.push(format!("args = [{}]", list.join(", ")));
                }
            }
            other => return Err(format!("the page cannot write the option {other}")),
        }
    }
    if !env.is_empty() {
        lines.push(format!("env = {{ {} }}", env.join(", ")));
    }
    Ok(lines.join("\n") + "\n")
}

/// Adds a server that Codex lacks as a new table at the end of ~/.codex/config.toml, and checks that the
/// file still reads.
fn codex_add(home: &Path, name: &str, server: &Server) -> Result<(), String> {
    let path = codex_config(home);
    let table = codex_table(name, server)?;
    let _lock = crate::toolplugins::config_lock();
    let old = crate::toolplugins::read_config(&path)?;
    let mut new = old.trim_end().to_string();
    if !new.is_empty() {
        new.push_str("\n\n");
    }
    new.push_str(&table);
    let parsed: toml::Table = toml::from_str(&new)
        .map_err(|e| format!("the new table would break ~/.codex/config.toml: {e}"))?;
    if !parsed
        .get("mcp_servers")
        .and_then(|t| t.get(name))
        .is_some_and(toml::Value::is_table)
    {
        return Err(format!(
            "the page could not add {name} to ~/.codex/config.toml"
        ));
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("cannot make ~/.codex: {e}"))?;
    }
    // A new config can get secrets, so only you can read it. An old one keeps its mode.
    let mode = (!path.exists()).then_some(0o600);
    crate::atomic::write(&path, &new, mode)
        .map_err(|e| format!("cannot save ~/.codex/config.toml: {e}"))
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
                    json!({ "claude": { "state": "needs_login", "url": "https://mcp.figma.com/mcp", "endpoint": "https://mcp.figma.com/mcp" } }),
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
        // Two servers on one host with other paths are two servers, though the page shows only the host.
        let stacked = vec![(
            "team-a".to_string(),
            server(json!({ "type": "http", "url": "https://a.example/team-a/mcp" })),
            "tools/team-a".to_string(),
        )];
        let mut servers = vec![(
            "team-b".to_string(),
            server(
                json!({ "claude": { "state": "ok", "url": "https://a.example", "endpoint": "https://a.example/team-b/mcp" } }),
            ),
        )];
        match_connectors(&mut servers, &stacked, &[], &mut HashSet::new());
        assert!(servers[0].1.get("stack").is_none());
    }

    #[test]
    fn knows_servers_that_an_app_runs() {
        let pencil = server(json!({ "type": "http", "url": "http://localhost:3845/mcp" }));
        assert!(app_managed(&pencil));
        let v6 = server(json!({ "type": "http", "url": "http://[::1]:9000/mcp" }));
        assert!(app_managed(&v6));
        let bundle = server(
            json!({ "type": "stdio", "command": "/Applications/Rhino 8.app/Contents/Resources/mcp" }),
        );
        assert!(app_managed(&bundle));
        let remote = server(json!({ "type": "http", "url": "https://localhost.example.com/mcp" }));
        assert!(!app_managed(&remote));
        let npx = server(json!({ "type": "stdio", "command": "npx" }));
        assert!(!app_managed(&npx));
    }

    #[test]
    fn keeps_secrets_out_of_the_copy() {
        let mut copy = from_claude_own(&json!({
            "type": "http",
            "url": "https://a.example/mcp",
            "headers": { "Authorization": "Bearer abc", "X-Var": "${KEY}" },
            "oauth": { "clientId": "id", "callbackPort": 8123 }
        }))
        .unwrap();
        let found = take_secrets(&mut copy);
        assert_eq!(found["headers"]["Authorization"], "Bearer abc");
        assert!(found["headers"].get("X-Var").is_none());
        let text = Value::Object(copy.clone()).to_string();
        assert!(!text.contains("abc"));
        assert_eq!(copy["definition"]["headers"]["X-Var"], "${KEY}");
        // A copy with no Keychain says so, and cannot turn on again.
        copy.insert("secrets".into(), json!({ "headers": ["Authorization"] }));
        copy.insert("kept".into(), json!(false));
        assert!(can_add("claude", "a", &copy).is_err());
        assert!(restore("claude", "a", copy).is_err());
    }

    #[test]
    fn keeps_arguments_and_url_queries_out_of_the_copy() {
        let mut copy =
            from_claude_own(&json!({ "command": "npx", "args": ["x-mcp", "--api-key", "k1"] }))
                .unwrap();
        let found = take_secrets(&mut copy);
        assert_eq!(found["args"], json!(["x-mcp", "--api-key", "k1"]));
        assert_eq!(copy["args"], json!([]));
        assert_eq!(copy["definition"]["args"], json!([]));
        let mut remote =
            from_claude_own(&json!({ "type": "http", "url": "https://a.example/mcp?key=k2" }))
                .unwrap();
        let found = take_secrets(&mut remote);
        assert_eq!(found["url"], "https://a.example/mcp?key=k2");
        assert_eq!(remote["url"], "https://a.example");
        assert!(!Value::Object(remote).to_string().contains("k2"));
    }

    #[test]
    fn offers_off_only_when_the_page_can_add_it_back() {
        let check = |agent: &str, value: &Value| {
            off_blocker(agent, "a", value.as_object().unwrap(), Some(value))
        };
        let plain = json!({ "type": "stdio", "command": "npx" });
        assert!(check("claude", &plain).is_none());
        assert!(off_blocker("claude", "a", plain.as_object().unwrap(), None).is_some());
        let pencil = json!({ "type": "http", "url": "http://localhost:3845/mcp" });
        assert!(check("claude", &pencil).is_some());
        assert!(check("codex", &pencil).is_some());
        let lost =
            json!({ "type": "stdio", "command": "x", "secrets": { "args": true }, "kept": false });
        assert!(check("claude", &lost).is_some());
    }

    #[test]
    fn keeps_only_pure_references_on_disk() {
        assert!(only_reference("${TOKEN}"));
        assert!(only_reference("Bearer ${TOKEN}"));
        assert!(only_reference("${input:key}"));
        assert!(!only_reference("${TENANT}-sk-live-123"));
        assert!(!only_reference("Bearer ${A} x"));
        assert!(!only_reference("${A:-secret default}"));
        assert!(!only_reference("Bearer ${API_KEY:-saved-token}"));
        assert!(!only_reference("${1A}"));
        assert!(only_reference("${_A1}"));
        let mut mixed =
            server(json!({ "type": "stdio", "command": "x", "env": { "K": "${T}:sk123" } }));
        assert_eq!(take_secrets(&mut mixed)["env"]["K"], "${T}:sk123");
    }

    #[test]
    fn keeps_a_signed_in_server_on() {
        let live = server(json!({ "type": "http", "url": "https://a.example/mcp" }));
        assert!(may_be_signed_in(&live));
        assert!(off_blocker("claude", "a", &live, None).is_some_and(|w| w.contains("sign-in")));
        let token = server(
            json!({ "type": "http", "url": "https://a.example/mcp", "headers": { "Authorization": "Bearer ${T}" } }),
        );
        assert!(!may_be_signed_in(&token));
        let key = server(
            json!({ "type": "sse", "url": "https://a.example/sse", "headers": { "X-API-Key": "" } }),
        );
        // A gateway key can stand in front of an OAuth server, so only Authorization counts.
        assert!(may_be_signed_in(&key));
        for name in [
            "X-Auth-Region",
            "X-Author",
            "X-Tokenizer",
            "X-Trace-Token",
            "X-Correlation-Token",
            "Proxy-Authorization",
            "PRIVATE-TOKEN",
        ] {
            let other = server(
                json!({ "type": "http", "url": "https://a.example/mcp", "headers": { name: "x" } }),
            );
            assert!(may_be_signed_in(&other), "{name}");
        }
        let stdio = server(json!({ "type": "stdio", "command": "x" }));
        assert!(!may_be_signed_in(&stdio));
    }

    #[test]
    fn keeps_the_oauth_server_url_out_of_the_copy() {
        let mut live = server(json!({ "type": "http", "url": "https://a.example/mcp",
            "definition": { "type": "http", "url": "https://a.example/mcp",
                "oauth": { "clientId": "c", "authServerMetadataUrl": "https://id.example/t/abc123/.well-known?key=k" } } }));
        let found = take_secrets(&mut live);
        assert_eq!(
            found["oauth"]["authServerMetadataUrl"],
            "https://id.example/t/abc123/.well-known?key=k"
        );
        assert_eq!(
            live["definition"]["oauth"]["authServerMetadataUrl"],
            "https://id.example"
        );
        assert_eq!(live["definition"]["oauth"]["clientId"], "c");
    }

    #[test]
    fn refuses_on_when_the_item_lacks_a_secret() {
        crate::keychain::set(
            SECRETS,
            "test-agent/partial",
            &json!({ "env": { "A": "1" } }).to_string(),
        )
        .unwrap();
        let copy = server(
            json!({ "type": "stdio", "command": "x", "env": { "A": "", "B": "" },
            "secrets": { "env": ["A", "B"] }, "kept": true }),
        );
        let err = restore("test-agent", "partial", copy.clone()).unwrap_err();
        assert!(err.contains("env B"), "{err}");
        crate::keychain::set(
            SECRETS,
            "test-agent/partial",
            &json!({ "env": { "A": "1", "B": "2" } }).to_string(),
        )
        .unwrap();
        let back = restore("test-agent", "partial", copy).unwrap();
        assert_eq!(back["env"], json!({ "A": "1", "B": "2" }));
    }

    #[test]
    fn refuses_a_long_definition_on_stdin() {
        let long = "x".repeat(MAX_STDIN + 1);
        assert!(run_with_input(&mut Command::new("/usr/bin/true"), &long).is_err());
        // A command that reads nothing and fails is a refusal, not an error.
        assert_eq!(
            run_with_input(&mut Command::new("/usr/bin/false"), "{}"),
            Ok(false)
        );
    }

    #[test]
    fn keeps_secrets_out_of_arguments() {
        assert_eq!(
            argv_risk(&json!({ "type": "http", "url": "https://a.example/mcp" })),
            None
        );
        assert!(
            argv_risk(&json!({ "type": "stdio", "command": "x", "env": { "K": "sk-1" } }))
                .is_some()
        );
        assert!(
            argv_risk(
                &json!({ "type": "http", "url": "https://a.example/mcp", "headers": { "X": "1" } })
            )
            .is_some()
        );
        assert!(
            argv_risk(&json!({ "type": "stdio", "command": "x", "args": ["--key", "k"] }))
                .is_some()
        );
        assert!(
            argv_risk(&json!({ "type": "http", "url": "https://a.example/mcp?key=1" })).is_some()
        );
        assert_eq!(
            argv_risk(&json!({ "type": "stdio", "command": "x", "args": [], "env": {} })),
            None
        );
        assert!(
            argv_risk(&json!({ "type": "http", "url": "https://a.example/mcp", "headersHelper": "echo k" }))
                .is_some()
        );
        assert!(
            argv_risk(&json!({ "type": "http", "url": "https://a.example/mcp", "oauth": {} }))
                .is_some()
        );
        let mut helper = server(
            json!({ "type": "http", "url": "https://a.example/mcp", "headersHelper": "printf 'Authorization: k'" }),
        );
        assert_eq!(
            take_secrets(&mut helper)["headersHelper"],
            "printf 'Authorization: k'"
        );
        assert_eq!(helper["headersHelper"], "");
    }

    #[test]
    fn checks_the_keychain_item_before_off() {
        let live =
            server(json!({ "type": "stdio", "command": "x", "args": ["a"], "env": { "K": "1" } }));
        // A different value is written again and read back, so the item then holds the live values.
        crate::keychain::set(
            SECRETS,
            "test-agent/held",
            &json!({ "env": { "K": "old" }, "args": ["a"] }).to_string(),
        )
        .unwrap();
        assert!(keychain_holds("test-agent", "held", &live));
        let item: Value =
            serde_json::from_str(&crate::keychain::get(SECRETS, "test-agent/held").unwrap())
                .unwrap();
        assert_eq!(item["env"]["K"], "1");
        let want = take_secrets(&mut live.clone());
        assert!(holds(&item, &want));
        assert!(!holds(
            &json!({ "env": { "K": "2" }, "args": ["a"] }),
            &want
        ));
        assert!(!holds(&json!({ "env": { "K": "1" } }), &want));
        let plain = server(json!({ "type": "http", "url": "https://a.example/mcp" }));
        assert!(keychain_holds("test-agent", "none", &plain));
    }

    #[test]
    fn keeps_an_unmarked_copy_whole_without_a_keychain() {
        // A copy saved before the marks, of a server that is off: with no Keychain, it stays as it was.
        let copy = server(json!({ "type": "stdio", "command": "x", "env": { "K": "sk-1" } }));
        let account = "test-agent/unmarked";
        set_keychain_off(true);
        STORED
            .lock()
            .unwrap()
            .get_or_insert_with(HashMap::new)
            .remove(account);
        let out = redact_stored("test-agent", "unmarked", copy.clone());
        set_keychain_off(false);
        assert_eq!(out, copy);
    }

    #[test]
    fn joins_a_new_secret_to_the_saved_item() {
        // The tests keep Keychain items in memory, so this never reaches the real Keychain.
        let joined = join_secrets(
            server(json!({ "args": ["--key", "k1"], "env": { "A": "a1" } })),
            server(json!({ "env": { "K": "${A:-fallback}" } })),
        );
        assert_eq!(joined["args"], json!(["--key", "k1"]));
        assert_eq!(joined["env"], json!({ "A": "a1", "K": "${A:-fallback}" }));

        let old = json!({ "args": ["--key", "k1"] }).to_string();
        assert!(crate::keychain::set(SECRETS, "test-agent/joined", &old).is_ok());
        let copy = server(json!({
            "type": "stdio", "command": "x", "args": [], "env": { "K": "${A:-fallback}" },
            "secrets": { "args": true }, "kept": true
        }));
        let out = redact("test-agent", "joined", copy, None);
        assert_eq!(out["secrets"]["args"], true);
        assert_eq!(out["secrets"]["env"], json!(["K"]));
        assert_eq!(out["env"]["K"], "");
        assert_eq!(out["kept"], true);
        let item: Value =
            serde_json::from_str(&crate::keychain::get(SECRETS, "test-agent/joined").unwrap())
                .unwrap();
        assert_eq!(item["args"], json!(["--key", "k1"]));
        assert_eq!(item["env"]["K"], "${A:-fallback}");

        // With no old item to join, the copy stays as it was, the new secret still in it, for the next read.
        let lost = server(json!({
            "type": "stdio", "command": "x", "env": { "K": "${A:-fallback}" },
            "secrets": { "args": true }, "kept": true
        }));
        assert_eq!(redact("test-agent", "missing", lost.clone(), None), lost);
    }

    #[test]
    fn tells_a_plugin_server_from_your_own() {
        let tables: toml::Table =
            toml::from_str("[figma]\nurl = \"https://my.example/mcp\"\n").unwrap();
        let mine = json!({ "type": "http", "url": "https://my.example/mcp" });
        let plugin = json!({ "type": "http", "url": "https://mcp.figma.com/mcp" });
        assert!(codex_owns(tables.get("figma"), &mine));
        assert!(!codex_owns(tables.get("figma"), &plugin));
        assert!(!codex_owns(None, &mine));
    }

    #[test]
    fn moves_a_url_with_a_token_in_its_path() {
        use crate::mcp::disk_url;
        assert_eq!(disk_url("https://a.example/team"), "https://a.example");
        assert_eq!(disk_url("https://a.example/mcp/"), "https://a.example/mcp/");
        assert_eq!(disk_url("https://a.example"), "https://a.example");
        assert_eq!(disk_url("https://a.example/mcp"), "https://a.example/mcp");
        assert_eq!(
            disk_url("https://a.example/v1/sse"),
            "https://a.example/v1/sse"
        );
        assert_eq!(
            disk_url("https://a.example/mcp/AbC9xYz123LongToken"),
            "https://a.example"
        );
        assert_eq!(
            disk_url("https://a.example/mcp/0123456789"),
            "https://a.example"
        );
        assert_eq!(disk_url("https://u:p@a.example/mcp"), "https://a.example");
        assert_eq!(claude_version("2.1.329 (Claude Code)"), [2, 1, 329]);
        assert!([2, 1, 300].as_slice() < CLAUDE_STDIN.as_slice());
    }

    #[test]
    fn writes_a_codex_table() {
        let stdio = server(
            json!({ "type": "stdio", "command": "npx", "args": ["-y", "x"], "env": { "K": "a\"b" } }),
        );
        let text = codex_table("shop", &stdio).unwrap();
        let parsed: toml::Table = toml::from_str(&text).unwrap();
        let table = &parsed["mcp_servers"]["shop"];
        assert_eq!(table["command"].as_str(), Some("npx"));
        assert_eq!(table["env"]["K"].as_str(), Some("a\"b"));
        let http = server(
            json!({ "type": "http", "url": "https://a.example/mcp", "bearerTokenEnvVar": "T" }),
        );
        let parsed: toml::Table = toml::from_str(&codex_table("a", &http).unwrap()).unwrap();
        assert_eq!(
            parsed["mcp_servers"]["a"]["bearer_token_env_var"].as_str(),
            Some("T")
        );
    }

    #[test]
    fn keeps_url_passwords_out_of_the_copy() {
        let mut remote =
            from_claude_own(&json!({ "type": "http", "url": "https://me:pw9@a.example/mcp" }))
                .unwrap();
        let found = take_secrets(&mut remote);
        assert_eq!(found["url"], "https://me:pw9@a.example/mcp");
        assert!(!Value::Object(remote).to_string().contains("pw9"));
    }

    #[test]
    fn leaves_on_a_claude_server_with_its_own_oauth_client() {
        let live = from_claude_own(&json!({ "type": "http", "url": "https://a.example/mcp", "oauth": { "clientId": "c" } })).unwrap();
        let copy = Value::Object(live.clone());
        assert!(off_blocker("claude", "a", &live, Some(&copy)).is_some());
        let codex = server(json!({ "type": "stdio", "command": "x", "cwd": "/a" }));
        assert!(off_blocker("codex", "a", &codex, None).is_none());
    }

    #[test]
    fn restores_the_whole_claude_definition() {
        let def = json!({ "type": "http", "url": "https://a.example/mcp", "oauth": { "clientId": "id", "callbackPort": 8123 } });
        let copy = from_claude_own(&def).unwrap();
        assert_eq!(to_claude(&copy).unwrap(), def);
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
