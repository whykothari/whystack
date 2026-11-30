//! The MCP servers of one project in each agent, with their health where the agent can check it, and
//! sign-in through the CLI of each agent. Each agent keeps its own tokens, so the page never sees one.

use crate::limits::ask_in;
use crate::mac::state_dir;
use crate::providers::{PROVIDERS, find_bin, load, run_capped, save_with, seconds_now};
use crate::setup::home;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

/// `claude mcp list` and the Codex app-server start each server to check its health, so a list can be slow.
const LIST_LIMIT: Duration = Duration::from_secs(60);
const LOGOUT_LIMIT: Duration = Duration::from_secs(20);
/// A sign-in waits for the browser. After this time the page stops it.
const LOGIN_LIMIT: Duration = Duration::from_secs(300);

/// The remote servers that each agent listed last, per project. A sign-in works only for one of them,
/// so no other text reaches the CLI as a server name.
static KNOWN: Mutex<Option<HashMap<String, Vec<String>>>> = Mutex::new(None);

struct Job {
    dir: PathBuf,
    agent: String,
    name: String,
    child: Child,
    started: Instant,
    state: &'static str,
}

static JOBS: Mutex<Vec<Job>> = Mutex::new(Vec::new());

/// Each server that one agent lists, with its state.
type Rows = Vec<(String, Value)>;

fn key(agent: &str, dir: &Path) -> String {
    format!("{agent}\0{}", dir.display())
}

fn agent_bin(agent: &str) -> Result<PathBuf, String> {
    if !PROVIDERS.iter().any(|p| p.id == agent && p.mcp) {
        return Err(format!(
            "the page cannot sign in to MCP servers through {agent}"
        ));
    }
    crate::connected::require(agent)?;
    find_bin(agent).ok_or_else(|| format!("cannot find the {agent} CLI on this computer"))
}

/// The agents whose MCP servers the page reads, in page order.
const READERS: [&str; 7] = [
    "claude",
    "codex",
    "opencode",
    "antigravity",
    "cursor",
    "vscode",
    "copilot",
];

/// How the page reads the MCP servers of an agent. "health": the agent starts each server and says if it
/// answers. "config": the agent has no such check, so the page reads only its settings.
pub fn check_kind(agent: &str) -> Option<&'static str> {
    match agent {
        "claude" | "codex" | "opencode" => Some("health"),
        "antigravity" | "cursor" | "vscode" | "copilot" => Some("config"),
        _ => None,
    }
}

/// One server as an agent sees it: its state, and whether it is remote, as only a remote server has a sign-in.
fn row(state: &str, remote: bool) -> Value {
    json!({ "state": state, "remote": remote })
}

/// A row with more facts: the kind of sign-in ("oauth", "token", or "none"), and a short detail such as the tool count.
fn row_with(state: &str, remote: bool, auth: Option<&str>, detail: Option<String>) -> Value {
    let mut value = row(state, remote);
    if let Some(auth) = auth {
        value["auth"] = json!(auth);
    }
    if let Some(detail) = detail {
        value["detail"] = json!(detail);
    }
    value
}

/// Removes the colour codes that a CLI can print.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            // A colour code is ESC [ ... and ends at a letter.
            for c in chars.by_ref() {
                if c.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Claude prints "<name>: <command or URL> - <status>". A plugin server name holds colons, so the name ends at the first ": ".
fn parse_claude(text: &str) -> Rows {
    text.lines()
        .filter_map(|line| {
            let (name, rest) = line.split_once(": ")?;
            // A claude.ai connector is remote too, and `claude mcp login` signs in to it.
            let remote =
                rest.contains("(HTTP)") || rest.contains("(SSE)") || name.starts_with("claude.ai ");
            let state = if rest.contains("Needs authentication") {
                "needs_login"
            } else if rest.contains("Pending approval") {
                "pending"
            } else if rest.contains("Connected") {
                "ok"
            } else if rest.contains("Failed") {
                "failed"
            } else if rest.contains(" - ") {
                "unknown"
            } else {
                return None;
            };
            let mut value = row(state, remote);
            // The URL of a remote server lets the page match a claude.ai connector to its stack tool.
            let target = rest.rsplit_once(" - ").map_or(rest, |(t, _)| t);
            let target = target
                .trim()
                .trim_end_matches("(HTTP)")
                .trim_end_matches("(SSE)")
                .trim();
            if remote && target.starts_with("https://") {
                // The page gets only the disk form of the URL. The endpoint, with its whole path, stays in
                // memory to tell two servers on one host apart, and leaves before the answer goes out.
                value["url"] = json!(shown_url(target));
                value["endpoint"] = json!(endpoint(target));
            }
            Some((name.trim().to_string(), value))
        })
        .collect()
}

/// A URL with no user-info (user:password@), no query, and no fragment, as each can hold a key.
pub(crate) fn clean_url(url: &str) -> String {
    let end = url.find(['?', '#']).unwrap_or(url.len());
    let url = &url[..end];
    let (scheme, rest) = url.split_once("://").map_or(("", url), |(s, r)| (s, r));
    let (authority, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    if scheme.is_empty() {
        format!("{host}{path}")
    } else {
        format!("{scheme}://{host}{path}")
    }
}

/// The paths that a URL may keep on disk and on the page. Any other path can hold a key, such as
/// /mcp/<token>, so a URL with one keeps only its scheme and host.
const PLAIN_PATHS: [&str; 7] = [
    "", "/mcp", "/sse", "/mcp/sse", "/v1/mcp", "/v1/sse", "/mcp/v1",
];

/// The form of a URL that may go on disk or to the page: the whole URL when it has no user-info, query, or
/// fragment and its path is one of PLAIN_PATHS, else only its scheme and host. The whole URL goes to the Keychain.
pub(crate) fn disk_url(url: &str) -> String {
    let clean = clean_url(url);
    let (scheme, rest) = clean.split_once("://").unwrap_or(("", clean.as_str()));
    let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    if clean == url && PLAIN_PATHS.contains(&path.trim_end_matches('/')) {
        return url.to_string();
    }
    if scheme.is_empty() {
        host.to_string()
    } else {
        format!("{scheme}://{host}")
    }
}

/// A URL with its whole path and query, to compare two servers: /mcp?tenant=a is not /mcp?tenant=b. Only the
/// user-info, the fragment, and a slash at the end of the path go. It can hold a key, so it never goes to the
/// page or to disk.
pub(crate) fn endpoint(url: &str) -> String {
    let url = url.split('#').next().unwrap_or(url);
    let (base, query) = url
        .split_once('?')
        .map_or((url, None), |(b, q)| (b, Some(q)));
    let base = clean_url(base);
    let base = base.trim_end_matches('/');
    match query {
        Some(q) if !q.is_empty() => format!("{base}?{q}"),
        _ => base.to_string(),
    }
}

/// The disk form of a URL with no slash at the end, as the page shows and matches it.
pub(crate) fn shown_url(url: &str) -> String {
    disk_url(url).trim_end_matches('/').to_string()
}

/// A server in the Codex settings, from `codex mcp list --json`.
struct CodexServer {
    name: String,
    enabled: bool,
    remote: bool,
    auth: String,
}

fn parse_codex(text: &str) -> Result<Vec<CodexServer>, String> {
    let list: Vec<Value> =
        serde_json::from_str(text).map_err(|e| format!("cannot read codex mcp list: {e}"))?;
    Ok(list
        .iter()
        .filter_map(|server| {
            Some(CodexServer {
                name: server["name"].as_str()?.to_string(),
                enabled: server["enabled"].as_bool() != Some(false),
                remote: server["transport"]["type"].as_str() != Some("stdio"),
                auth: server["auth_status"].as_str().unwrap_or("").to_string(),
            })
        })
        .collect())
}

/// The settings name a sign-in in snake case, and the app-server in camel case.
fn codex_auth(auth: &str) -> &'static str {
    match auth {
        "o_auth" | "oAuth" => "oauth",
        "bearer_token" | "bearerToken" => "token",
        "not_logged_in" | "notLoggedIn" => "needs",
        _ => "none",
    }
}

/// The state of one Codex server. `status` is its entry from the app-server, which starts each server.
/// Without it, the state comes from the settings only.
fn codex_state(
    enabled: bool,
    auth: &str,
    status: Option<&Value>,
) -> (&'static str, Option<String>) {
    if !enabled {
        return ("disabled", None);
    }
    let auth = match status.and_then(|s| s["authStatus"].as_str()) {
        Some(live) => codex_auth(live),
        None => codex_auth(auth),
    };
    let Some(status) = status else {
        return match auth {
            "needs" => ("needs_login", None),
            "oauth" => ("ok", None),
            "token" => ("token", None),
            _ => ("no_login", None),
        };
    };
    if auth == "needs" {
        return ("needs_login", None);
    }
    let error = status["toolsError"].as_str().map(str::to_string);
    let tools = status["tools"].as_object().map(|t| t.len());
    let count = tools.map(|n| format!("{n} {}", if n == 1 { "tool" } else { "tools" }));
    match status["runtimeStatus"].as_str() {
        Some("connected") => ("ok", count),
        Some("authenticationRequired") => ("needs_login", None),
        Some("failed" | "cancelled") => ("failed", error),
        Some("disabled") => ("disabled", None),
        Some(_) => ("unknown", None),
        // This Codex gives no runtime state. A server that answered gives its name and version.
        None if error.is_some() => ("failed", error),
        None if status["serverInfo"].is_object() => ("ok", count),
        None => ("failed", Some("did not start".to_string())),
    }
}

/// Codex rows: the settings, with the health of each server from the app-server when it answers.
/// Servers that only the app-server names, such as plugin servers, come after them.
fn codex_rows(config: &[CodexServer], status: Option<&[Value]>) -> Rows {
    let find = |name: &str| status.and_then(|all| all.iter().find(|s| s["name"] == name));
    let mut rows: Rows = config
        .iter()
        .map(|server| {
            let (state, detail) = codex_state(server.enabled, &server.auth, find(&server.name));
            let auth = codex_auth(&server.auth);
            (
                server.name.clone(),
                row_with(state, server.remote, Some(auth), detail),
            )
        })
        .collect();
    for live in status.unwrap_or_default() {
        let Some(name) = live["name"].as_str() else {
            continue;
        };
        if config.iter().any(|c| c.name == name) {
            continue;
        }
        let (state, detail) = codex_state(true, "", Some(live));
        let auth = codex_auth(live["authStatus"].as_str().unwrap_or(""));
        // `codex mcp login` knows only the servers in the settings, so this row has no sign-in.
        rows.push((name.to_string(), row_with(state, false, Some(auth), detail)));
    }
    rows
}

/// Asks the Codex app-server for the state of each server. It starts each one, as `claude mcp list` does.
fn codex_status(bin: &Path, dir: &Path) -> Result<Vec<Value>, String> {
    let reply = ask_in(
        Some(dir),
        bin,
        &["app-server"],
        &[
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize",
                    "params": { "clientInfo": { "name": "whystack-ui", "version": env!("CARGO_PKG_VERSION") } } }),
            json!({ "jsonrpc": "2.0", "method": "initialized" }),
            json!({ "jsonrpc": "2.0", "id": 2, "method": "mcpServerStatus/list",
                    "params": { "detail": "toolsAndAuthOnly", "limit": 200 } }),
        ],
        |v| v["id"] == 2,
    )?;
    if let Some(error) = reply["error"]["message"].as_str() {
        return Err(error.to_string());
    }
    reply["result"]["data"]
        .as_array()
        .cloned()
        .ok_or_else(|| "the app-server gave no server list".to_string())
}

/// The size of the tool list of each server that the Codex app-server started: the number of tools, the bytes of
/// their names, descriptions, and input schemas as compact JSON, and the bytes of their names alone. Most agents now
/// put only the names in a new session and load a full tool when the agent uses it. The context estimate of the Apply
/// page reads it.
fn tool_sizes(status: &[Value]) -> serde_json::Map<String, Value> {
    status
        .iter()
        .filter_map(|server| {
            let name = server["name"].as_str()?;
            let tools = server["tools"].as_object().filter(|t| !t.is_empty())?;
            let bytes: usize = tools.values().map(|t| t.to_string().len()).sum();
            let names: usize = tools.keys().map(|k| k.len() + 1).sum();
            Some((name.to_string(), json!({ "tools": tools.len(), "bytes": bytes, "names": names })))
        })
        .collect()
}

/// A server gives the same tools in each project, so each Codex check adds its sizes to one file in the state folder.
const SIZES: &str = "mcp-tool-sizes.json";
static SIZES_LOCK: Mutex<()> = Mutex::new(());

fn keep_sizes(status: &[Value]) {
    let found = tool_sizes(status);
    let Ok(dir) = state_dir() else { return };
    if found.is_empty() {
        return;
    }
    let _lock = SIZES_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let path = dir.join(SIZES);
    let mut all = load(&path).and_then(|v| v.as_object().cloned()).unwrap_or_default();
    all.extend(found);
    let _ = save_with(&path, &Value::Object(all).to_string(), None);
}

/// The tool list sizes from all Codex checks so far. A server that no check started is not in it.
pub fn sizes_json() -> Result<String, String> {
    Ok(load(&state_dir()?.join(SIZES)).unwrap_or_else(|| json!({})).to_string())
}

/// OpenCode prints "<mark> <name>  <status>", such as "✓ context7  connected". Other lines, such as
/// a URL under a server, have no status word, so the page skips them.
fn parse_opencode(text: &str) -> Rows {
    const MARKS: &[char] = &['✓', '✗', '⚠', '●', '○', '◇', '◆', '│', '┌', '└', '■', '*'];
    plain(text)
        .lines()
        .filter_map(|line| {
            let line = line.trim_start_matches(|c: char| c.is_whitespace() || MARKS.contains(&c));
            let (name, status) = line.split_once(char::is_whitespace)?;
            let status = status.trim().to_lowercase();
            let state = if status.starts_with("needs auth") {
                "needs_login"
            } else if status.starts_with("connected") {
                "ok"
            } else if status.starts_with("disabled") {
                "disabled"
            } else if status.starts_with("failed") || status.starts_with("needs client") {
                "failed"
            } else {
                return None;
            };
            let detail = (state == "failed").then(|| status.clone());
            Some((name.to_string(), row_with(state, false, None, detail)))
        })
        .collect()
}

/// Antigravity prints a table: NAME, TYPE, STATUS, and COMMAND/URL. STATUS says only "enabled" or "disabled".
fn parse_antigravity(text: &str) -> Rows {
    plain(text)
        .lines()
        .filter_map(|line| {
            let mut cells = line.split_whitespace();
            let (name, kind, status) = (cells.next()?, cells.next()?, cells.next()?);
            if name == "NAME" {
                return None;
            }
            let state = match status {
                "enabled" => "listed",
                "disabled" => "disabled",
                _ => return None,
            };
            Some((name.to_string(), row(state, kind != "stdio")))
        })
        .collect()
}

/// Drops the comments and the trailing commas that VS Code and Cursor allow in their JSON settings.
pub(crate) fn strict_json(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let (mut i, mut in_string) = (0, false);
    while i < chars.len() {
        let c = chars[i];
        if in_string {
            out.push(c);
            if c == '\\' && i + 1 < chars.len() {
                out.push(chars[i + 1]);
                i += 1;
            } else if c == '"' {
                in_string = false;
            }
        } else if c == '"' {
            in_string = true;
            out.push(c);
        } else if c == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        } else if c == '/' && chars.get(i + 1) == Some(&'*') {
            i += 2;
            while i < chars.len() && !(chars[i] == '*' && chars.get(i + 1) == Some(&'/')) {
                i += 1;
            }
            i += 2;
            continue;
        } else if c == '}' || c == ']' {
            // A comma with only space or comments before the } or ] is a trailing comma.
            let end = out.trim_end().len();
            if out[..end].ends_with(',') {
                out.truncate(end - 1);
            }
            out.push(c);
        } else {
            out.push(c);
        }
        i += 1;
    }
    out
}

/// The servers in one settings file, under `key`. A missing file gives None.
fn config_file(path: &Path, key: &str) -> Result<Option<Rows>, String> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Ok(None);
    };
    let value: Value = serde_json::from_str(&strict_json(&text))
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let Some(servers) = value[key].as_object() else {
        return Ok(Some(Vec::new()));
    };
    Ok(Some(
        servers
            .iter()
            .map(|(name, server)| {
                let off = server["disabled"] == true || server["enabled"] == false;
                let kind = server["type"].as_str().unwrap_or("");
                let remote =
                    server["url"].is_string() || matches!(kind, "http" | "sse" | "streamable-http");
                (
                    name.clone(),
                    row(if off { "disabled" } else { "listed" }, remote),
                )
            })
            .collect(),
    ))
}

/// The servers in the settings files of an agent with no check. A project file comes first, so its server wins.
fn config_rows(files: &[PathBuf], key: &str) -> Result<Option<Rows>, String> {
    let mut found = None;
    for path in files {
        if let Some(rows) = config_file(path, key)? {
            let all: &mut Rows = found.get_or_insert_with(Vec::new);
            for (name, value) in rows {
                if !all.iter().any(|(n, _)| *n == name) {
                    all.push((name, value));
                }
            }
        }
    }
    Ok(found)
}

/// The settings files of the agents with no check: the project file, then the file of your user.
pub(crate) fn config_files(agent: &str, dir: &Path, home: &Path) -> (Vec<PathBuf>, &'static str) {
    let project = |rel: &str| (dir != home).then(|| dir.join(rel));
    let user_code = if cfg!(target_os = "macos") {
        home.join("Library/Application Support/Code/User/mcp.json")
    } else {
        home.join(".config/Code/User/mcp.json")
    };
    match agent {
        "cursor" => (
            project(".cursor/mcp.json")
                .into_iter()
                .chain([home.join(".cursor/mcp.json")])
                .collect(),
            "mcpServers",
        ),
        "vscode" => (
            project(".vscode/mcp.json")
                .into_iter()
                .chain([user_code])
                .collect(),
            "servers",
        ),
        "copilot" => (vec![home.join(".copilot/mcp-config.json")], "mcpServers"),
        _ => (Vec::new(), ""),
    }
}

/// Runs `<bin> <args>` in the project folder and gives its text.
fn run_in(agent: &str, bin: &Path, dir: &Path, args: &[&str]) -> Result<String, String> {
    let mut command = Command::new(bin);
    command.current_dir(dir).args(args);
    let (ok, text) = run_capped(&mut command, LIST_LIMIT)?;
    if !ok {
        return Err(format!("{agent} {} failed", args.join(" ")));
    }
    Ok(text)
}

/// The servers of one agent. None when the agent is not on this computer.
fn list(agent: &str, dir: &Path) -> Result<Option<Rows>, String> {
    let bin = |name: &str| find_bin(name);
    let rows = match agent {
        "claude" => {
            let Some(bin) = bin("claude") else {
                return Ok(None);
            };
            parse_claude(&run_in(agent, &bin, dir, &["mcp", "list"])?)
        }
        "codex" => {
            let Some(bin) = bin("codex") else {
                return Ok(None);
            };
            let text = run_in(agent, &bin, dir, &["mcp", "list", "--json"])?;
            let config = parse_codex(&text)?;
            if home().as_deref() == Some(dir) {
                crate::mcpsync::keep_codex(serde_json::from_str(&text).unwrap_or_default());
            }
            // When the app-server fails, the rows keep the states from the settings.
            let status = codex_status(&bin, dir).ok();
            if let Some(status) = &status {
                keep_sizes(status);
            }
            codex_rows(&config, status.as_deref())
        }
        "opencode" => {
            let Some(bin) = bin("opencode") else {
                return Ok(None);
            };
            parse_opencode(&run_in(agent, &bin, dir, &["mcp", "list"])?)
        }
        "antigravity" => {
            let Some(bin) = bin("agy") else {
                return Ok(None);
            };
            parse_antigravity(&run_in(agent, &bin, dir, &["mcp", "list"])?)
        }
        _ => {
            let home = home().ok_or("cannot find your home folder")?;
            let (files, key) = config_files(agent, dir, &home);
            match config_rows(&files, key)? {
                Some(rows) => rows,
                None => return Ok(None),
            }
        }
    };
    if PROVIDERS.iter().any(|p| p.id == agent && p.mcp) {
        let remote: Vec<String> = rows
            .iter()
            .filter(|(_, r)| r["remote"] == true)
            .map(|(n, _)| n.clone())
            .collect();
        KNOWN
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get_or_insert_with(HashMap::new)
            .insert(key(agent, dir), remote);
    }
    Ok(Some(rows))
}

fn jobs_for(dir: &Path) -> Vec<Value> {
    let mut jobs = JOBS.lock().unwrap_or_else(|p| p.into_inner());
    for job in jobs.iter_mut().filter(|j| j.state == "waiting") {
        match job.child.try_wait() {
            Ok(Some(status)) => job.state = if status.success() { "done" } else { "failed" },
            Ok(None) if job.started.elapsed() > LOGIN_LIMIT => {
                let _ = job.child.kill();
                let _ = job.child.wait();
                job.state = "timed_out";
            }
            Ok(None) => {}
            Err(_) => job.state = "failed",
        }
    }
    jobs.iter()
        .filter(|j| j.dir == dir)
        .map(|j| json!({ "agent": j.agent, "name": j.name, "state": j.state }))
        .collect()
}

/// "~" means the servers of your user, outside any project. Any other folder must be a project that whystack knows,
/// or a listed project, which can get its first mode.
fn resolve(dir: &str) -> Result<PathBuf, String> {
    if dir == "~" {
        home().ok_or_else(|| "cannot find your home folder".to_string())
    } else {
        crate::workspace::allowed(dir)
    }
}

fn dir_from(value: &Value) -> Result<PathBuf, String> {
    resolve(value["dir"].as_str().ok_or("dir is missing")?)
}

/// The MCP servers of a project in each agent. All agents are read at the same time. An agent that is
/// not on this computer gets no column, and on a project page neither does an agent that lists no server.
/// The servers of your user are saved after each check, so the Tools page can show them at once.
/// Without `fresh`, the saved check comes back with `cached`. The page then asks with `fresh` and draws that.
pub fn status_json(dir: &str, fresh: bool) -> Result<String, String> {
    let path = resolve(dir)?;
    let file = (dir == "~")
        .then(|| state_dir().map(|d| d.join(SAVED)))
        .transpose()?;
    if !fresh && let Some(mut saved) = file.as_deref().and_then(load) {
        // A saved check can hold an agent that you disconnected since. Its column drops out at once.
        if let Some(agents) = saved["agents"].as_array_mut() {
            agents.retain(|a| a.as_str().is_some_and(crate::connected::usable));
        }
        saved["cached"] = json!(true);
        saved["jobs"] = json!(jobs_for(&path));
        return Ok(saved.to_string());
    }
    let mut result = read_all(&path);
    result["checkedAt"] = json!(seconds_now());
    // Jobs live only in this process, so they are added after the save.
    // The file holds the server URLs, so only you can read it, as with the saved server copies.
    if let Some(file) = file
        && let Err(e) = save_with(&file, &result.to_string(), Some(0o600))
    {
        result["saveError"] = json!(e);
    }
    result["cached"] = json!(false);
    result["jobs"] = json!(jobs_for(&path));
    Ok(result.to_string())
}

/// The last check of the servers of your user, in the state folder.
const SAVED: &str = "mcp-status.json";

fn read_all(dir: &Path) -> Value {
    let dir = dir.to_path_buf();
    let results: Vec<(&str, Result<Option<Rows>, String>)> = thread::scope(|scope| {
        // whystack asks only the agents that you connected and that are installed and signed in.
        let handles: Vec<_> = READERS
            .iter()
            .filter(|agent| crate::connected::usable(agent))
            .map(|&agent| {
                let dir = &dir;
                (agent, scope.spawn(move || list(agent, dir)))
            })
            .collect();
        handles
            .into_iter()
            .map(|(agent, h)| {
                (
                    agent,
                    h.join()
                        .unwrap_or_else(|_| Err("the read stopped".to_string())),
                )
            })
            .collect()
    });
    let mut agents = Vec::new();
    let mut servers: Vec<(String, serde_json::Map<String, Value>)> = Vec::new();
    let mut errors = serde_json::Map::new();
    // On the page of your user, an agent with no server keeps its column, so a switch can turn a server on in it.
    let user = home().as_deref() == Some(dir.as_path());
    for (agent, result) in results {
        match result {
            Ok(None) => {}
            Ok(Some(rows)) if rows.is_empty() && !user => {}
            Ok(Some(rows)) => {
                agents.push(agent);
                for (name, value) in rows {
                    match servers.iter_mut().find(|(n, _)| *n == name) {
                        Some((_, entry)) => {
                            entry.insert(agent.to_string(), value);
                        }
                        None => servers.push((
                            name,
                            serde_json::Map::from_iter([(agent.to_string(), value)]),
                        )),
                    }
                }
            }
            Err(e) => {
                agents.push(agent);
                errors.insert(agent.to_string(), json!(e));
            }
        }
    }
    // On the page of your user, Claude and Codex get a switch per server, with the servers that they lack.
    if user {
        // Saved copies that cannot be read stop the switches, and the page says why under each agent.
        if let Err(e) = crate::mcpsync::add_switches(&mut servers, &agents) {
            for agent in crate::mcpsync::AGENTS.iter().filter(|a| agents.contains(a)) {
                errors.entry(agent.to_string()).or_insert_with(|| json!(e));
            }
        }
    }
    servers.sort_by(|a, b| a.0.cmp(&b.0));
    let servers: Vec<Value> = servers
        .into_iter()
        .map(|(name, mut agents)| {
            for cell in agents.values_mut().filter_map(Value::as_object_mut) {
                cell.remove("endpoint");
            }
            agents.insert("name".to_string(), json!(name));
            Value::Object(agents)
        })
        .collect();
    let checks: serde_json::Map<String, Value> = agents
        .iter()
        .map(|a| (a.to_string(), json!(check_kind(a))))
        .collect();
    json!({ "agents": agents, "checks": checks, "servers": servers, "errors": errors, "switches": user })
}

pub fn jobs_json(dir: &str) -> Result<String, String> {
    Ok(json!({ "jobs": jobs_for(&resolve(dir)?) }).to_string())
}

/// Checks the request against the last list, so only a listed remote server of a known agent gets a command.
fn checked(body: &str) -> Result<(PathBuf, String, String, PathBuf), String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let dir = dir_from(&value)?;
    let agent = value["agent"]
        .as_str()
        .ok_or("agent is missing")?
        .to_string();
    let name = value["name"].as_str().ok_or("name is missing")?.to_string();
    let bin = agent_bin(&agent)?;
    let known = KNOWN
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .as_ref()
        .and_then(|k| k.get(&key(&agent, &dir)).cloned())
        .unwrap_or_default();
    if name.starts_with('-') || !known.contains(&name) {
        return Err(format!(
            "{agent} lists no remote server named {name} here; check again first"
        ));
    }
    Ok((dir, agent, name, bin))
}

/// Starts a sign-in in the background. The CLI opens the browser and waits there, so the page asks for the state later.
/// Its output stays out of the page, because it can hold the sign-in link.
pub fn login_json(body: &str) -> Result<String, String> {
    let (dir, agent, name, bin) = checked(body)?;
    let mut jobs = JOBS.lock().unwrap_or_else(|p| p.into_inner());
    if jobs
        .iter()
        .any(|j| j.state == "waiting" && j.dir == dir && j.agent == agent && j.name == name)
    {
        return Err(format!(
            "a sign-in to {name} in {agent} already waits for the browser"
        ));
    }
    let child = Command::new(bin)
        .current_dir(&dir)
        .args(["mcp", "login", &name])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot start {agent} mcp login: {e}"))?;
    jobs.retain(|j| !(j.dir == dir && j.agent == agent && j.name == name));
    jobs.push(Job {
        dir,
        agent,
        name,
        child,
        started: Instant::now(),
        state: "waiting",
    });
    Ok(json!({ "ok": true }).to_string())
}

pub fn logout_json(body: &str) -> Result<String, String> {
    let (dir, _, name, bin) = checked(body)?;
    let mut command = Command::new(bin);
    command.current_dir(&dir).args(["mcp", "logout", &name]);
    let (ok, _) = run_capped(&mut command, LOGOUT_LIMIT)?;
    Ok(json!({ "ok": ok }).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_and_reads_the_last_check() {
        let dir = std::env::temp_dir().join(format!("whystack-mcp-saved-{}", std::process::id()));
        let file = dir.join("state").join(SAVED);
        assert_eq!(load(&file), None);
        let first = json!({ "agents": ["claude"], "servers": [{ "name": "a", "claude": { "state": "ok" } }], "checkedAt": 1 });
        save_with(&file, &first.to_string(), Some(0o600)).unwrap();
        assert_eq!(load(&file), Some(first));
        // A new check replaces the saved one.
        let second = json!({ "agents": ["claude", "codex"], "servers": [], "checkedAt": 2 });
        save_with(&file, &second.to_string(), Some(0o600)).unwrap();
        assert_eq!(load(&file), Some(second));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&file).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        // A broken file counts as no saved check, so the page asks each agent again.
        std::fs::write(&file, "{ not json").unwrap();
        assert_eq!(load(&file), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn reads_claude_list() {
        let text = "Checking MCP server health…\n\n\
            plugin:canva:canva: https://mcp.canva.com/mcp (HTTP) - ⚠ Needs authentication\n\
            pencil: /x/pen --stdio - ✔ Connected\n\
            team: https://a.example/mcp (HTTP) - ⏸ Pending approval\n\
            claude.ai Figma: https://mcp.figma.com/mcp - ! Needs authentication\n";
        let rows = parse_claude(text);
        let names: Vec<&str> = rows.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            ["plugin:canva:canva", "pencil", "team", "claude.ai Figma"]
        );
        let with_url = |mut value: Value, url: &str| {
            value["url"] = json!(url);
            value["endpoint"] = json!(url);
            value
        };
        assert_eq!(
            rows[0].1,
            with_url(row("needs_login", true), "https://mcp.canva.com/mcp")
        );
        assert_eq!(rows[1].1, row("ok", false));
        assert_eq!(
            rows[2].1,
            with_url(row("pending", true), "https://a.example/mcp")
        );
        assert_eq!(
            rows[3].1,
            with_url(row("needs_login", true), "https://mcp.figma.com/mcp")
        );
        assert_eq!(
            shown_url("https://a.example/mcp/?key=1#x"),
            "https://a.example"
        );
        assert_eq!(shown_url("https://a.example/mcp/"), "https://a.example/mcp");
        assert_eq!(
            endpoint("https://u:p@a.example/mcp/?tenant=a#x"),
            "https://a.example/mcp?tenant=a"
        );
        assert_ne!(
            endpoint("https://a.example/mcp?tenant=a"),
            endpoint("https://a.example/mcp?tenant=b")
        );
        assert_eq!(endpoint("https://a.example/mcp/"), "https://a.example/mcp");
        assert_eq!(
            clean_url("https://me:pw@a.example:8443/mcp?key=1"),
            "https://a.example:8443/mcp"
        );
        assert_eq!(clean_url("https://a.example/a@b"), "https://a.example/a@b");
    }

    #[test]
    fn reads_codex_list() {
        let text = r#"[{"name":"linear","enabled":true,"auth_status":"not_logged_in","transport":{"type":"streamable_http"}},
            {"name":"pencil","enabled":true,"auth_status":"unsupported","transport":{"type":"stdio"}},
            {"name":"old","enabled":false,"auth_status":"o_auth","transport":{"type":"streamable_http"}}]"#;
        let config = parse_codex(text).unwrap();
        let rows = codex_rows(&config, None);
        assert_eq!(
            rows[0].1,
            row_with("needs_login", true, Some("needs"), None)
        );
        assert_eq!(rows[1].1, row_with("no_login", false, Some("none"), None));
        assert_eq!(rows[2].1, row_with("disabled", true, Some("oauth"), None));
    }

    #[test]
    fn reads_codex_health() {
        let config = parse_codex(
            r#"[{"name":"pencil","enabled":true,"auth_status":"unsupported","transport":{"type":"stdio"}},
                {"name":"broken","enabled":true,"auth_status":"unsupported","transport":{"type":"stdio"}},
                {"name":"off","enabled":false,"auth_status":"unsupported","transport":{"type":"stdio"}},
                {"name":"docs","enabled":true,"auth_status":"o_auth","transport":{"type":"streamable_http"}}]"#,
        )
        .unwrap();
        let status: Vec<Value> = serde_json::from_str(
            r#"[{"name":"pencil","authStatus":"unsupported","runtimeStatus":null,"serverInfo":{"name":"pen"},"tools":{"a":{},"b":{}},"toolsError":null},
                {"name":"broken","authStatus":"unsupported","runtimeStatus":null,"serverInfo":null,"tools":{},"toolsError":"spawn failed"},
                {"name":"off","authStatus":"unsupported","runtimeStatus":null,"serverInfo":null,"tools":{}},
                {"name":"docs","authStatus":"notLoggedIn","runtimeStatus":"authenticationRequired","tools":{}},
                {"name":"codex_apps","authStatus":"bearerToken","runtimeStatus":"connected","tools":{"x":{}},"httpOrigin":"https://a.example"}]"#,
        )
        .unwrap();
        let rows = codex_rows(&config, Some(&status));
        assert_eq!(
            rows[0].1,
            row_with("ok", false, Some("none"), Some("2 tools".into()))
        );
        assert_eq!(
            rows[1].1,
            row_with("failed", false, Some("none"), Some("spawn failed".into()))
        );
        assert_eq!(rows[2].1, row_with("disabled", false, Some("none"), None));
        assert_eq!(
            rows[3].1,
            row_with("needs_login", true, Some("oauth"), None)
        );
        assert_eq!(rows[4].0, "codex_apps");
        assert_eq!(
            rows[4].1,
            row_with("ok", false, Some("token"), Some("1 tool".into()))
        );
    }

    #[test]
    fn measures_the_tool_list_of_each_started_server() {
        let status: Vec<Value> = serde_json::from_str(
            r#"[{"name":"pencil","tools":{"a":{"name":"a","description":"Draw.","inputSchema":{"type":"object"}},"b":{"name":"b"}}},
                {"name":"broken","tools":{},"toolsError":"spawn failed"},
                {"name":"off"}]"#,
        )
        .unwrap();
        let sizes = tool_sizes(&status);
        let a = r#"{"name":"a","description":"Draw.","inputSchema":{"type":"object"}}"#.len();
        let b = r#"{"name":"b"}"#.len();
        assert_eq!(sizes["pencil"], json!({ "tools": 2, "bytes": a + b, "names": 4 }));
        assert_eq!(sizes.len(), 1, "a server with no tools has no size: {sizes:?}");
    }

    #[test]
    fn reads_opencode_list() {
        let text = "\u{1b}[32m✓\u{1b}[0m context7  connected\n\
            │      https://mcp.context7.com/mcp\n\
            ⚠ supabase:supabase  needs authentication\n\
            ✗ broken  failed: spawn ENOENT\n\
            ○ old  disabled\n\
            └  4 server(s)\n";
        let rows = parse_opencode(text);
        let names: Vec<&str> = rows.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["context7", "supabase:supabase", "broken", "old"]);
        assert_eq!(rows[0].1["state"], "ok");
        assert_eq!(rows[1].1["state"], "needs_login");
        assert_eq!(
            rows[2].1,
            row_with("failed", false, None, Some("failed: spawn enoent".into()))
        );
        assert_eq!(rows[3].1["state"], "disabled");
    }

    #[test]
    fn reads_antigravity_list() {
        let text = "NAME  TYPE   STATUS    COMMAND/URL\n\
            fs    stdio  enabled   npx -y fs\n\
            web   http   disabled  https://a.example/mcp\n";
        let rows = parse_antigravity(text);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].1, row("listed", false));
        assert_eq!(rows[1].1, row("disabled", true));
        assert!(parse_antigravity("No MCP servers configured.\n").is_empty());
    }

    #[test]
    fn reads_settings_with_comments() {
        let text = r#"{
            // A comment, with a "quote".
            "servers": {
                "docs": { "type": "http", "url": "https://a.example/mcp", },
                /* off */ "old": { "command": "x", "disabled": true },
                "pen": { "command": "a//b", "args": ["--x",], },
            },
        }"#;
        let value: Value = serde_json::from_str(&strict_json(text)).unwrap();
        assert_eq!(value["servers"]["pen"]["command"], "a//b");
        let dir = std::env::temp_dir().join(format!("whystack-mcp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("mcp.json");
        std::fs::write(&path, text).unwrap();
        let rows = config_rows(&[dir.join("none.json"), path.clone()], "servers")
            .unwrap()
            .unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(rows[0], ("docs".to_string(), row("listed", true)));
        assert_eq!(rows[1].1, row("disabled", false));
        assert_eq!(rows[2].1, row("listed", false));
        assert!(
            config_rows(&[dir.join("none.json")], "servers")
                .unwrap()
                .is_none()
        );
    }
}
