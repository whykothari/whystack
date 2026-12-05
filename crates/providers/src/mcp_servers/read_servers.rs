use super::*;

pub const LIST_LIMIT: Duration = Duration::from_secs(60);
pub const LOGOUT_LIMIT: Duration = Duration::from_secs(20);
pub const LOGIN_LIMIT: Duration = Duration::from_secs(300);

pub static KNOWN: Mutex<Option<HashMap<String, Vec<String>>>> = Mutex::new(None);

pub struct Job {
    pub dir: PathBuf,
    pub agent: String,
    pub name: String,
    pub child: Child,
    pub started: Instant,
    pub state: &'static str,
}

pub static JOBS: Mutex<Vec<Job>> = Mutex::new(Vec::new());

pub type Rows = Vec<(String, Value)>;

pub fn key(agent: &str, dir: &Path) -> String {
    format!("{agent}\0{}", dir.display())
}

pub fn agent_bin(agent: &str) -> Result<PathBuf, String> {
    if !AGENTS.iter().any(|p| p.id == agent && p.mcp) {
        return Err(format!(
            "the page cannot sign in to MCP servers through {agent}"
        ));
    }
    crate::agents::connected_agents::require(agent)?;
    find_bin(agent).ok_or_else(|| format!("cannot find the {agent} CLI on this computer"))
}

pub const READERS: [&str; 7] = [
    "claude",
    "codex",
    "opencode",
    "antigravity",
    "cursor",
    "vscode",
    "copilot",
];

pub fn check_kind(agent: &str) -> Option<&'static str> {
    match agent {
        "claude" | "codex" | "opencode" => Some("health"),
        "antigravity" | "cursor" | "vscode" | "copilot" => Some("config"),
        _ => None,
    }
}

pub fn row(state: &str, remote: bool) -> Value {
    json!({ "state": state, "remote": remote })
}

pub fn row_with(state: &str, remote: bool, auth: Option<&str>, detail: Option<String>) -> Value {
    let mut value = row(state, remote);
    if let Some(auth) = auth {
        value["auth"] = json!(auth);
    }
    if let Some(detail) = detail {
        value["detail"] = json!(detail);
    }
    value
}

pub fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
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

pub fn parse_claude(text: &str) -> Rows {
    text.lines()
        .filter_map(|line| {
            let (name, rest) = line.split_once(": ")?;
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
            let target = rest.rsplit_once(" - ").map_or(rest, |(t, _)| t);
            let target = target
                .trim()
                .trim_end_matches("(HTTP)")
                .trim_end_matches("(SSE)")
                .trim();
            if remote && target.starts_with("https://") {
                value["url"] = json!(shown_url(target));
                value["endpoint"] = json!(endpoint(target));
            }
            Some((name.trim().to_string(), value))
        })
        .collect()
}

pub fn clean_url(url: &str) -> String {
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

pub const PLAIN_PATHS: [&str; 7] = [
    "", "/mcp", "/sse", "/mcp/sse", "/v1/mcp", "/v1/sse", "/mcp/v1",
];

pub fn disk_url(url: &str) -> String {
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

pub fn endpoint(url: &str) -> String {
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

pub fn shown_url(url: &str) -> String {
    disk_url(url).trim_end_matches('/').to_string()
}

pub struct CodexServer {
    pub name: String,
    pub enabled: bool,
    pub remote: bool,
    pub auth: String,
}

pub fn parse_codex(text: &str) -> Result<Vec<CodexServer>, String> {
    let list: Vec<Value> =
        serde_json::from_str(text).map_err(|e| format!("cannot read codex mcp list: {e}"))?;
    Ok(list
        .iter()
        .filter_map(|server| {
            Some(CodexServer {
                name: server["name"].as_str()?.to_string(),
                enabled: server["enabled"].as_bool() != Some(false),
                remote: server["transport"]["type"].as_str() != Some("stdio"),
                auth: camel(server["auth_status"].as_str().unwrap_or("")),
            })
        })
        .collect())
}

pub fn camel(snake: &str) -> String {
    let mut parts = snake.split('_');
    let mut out = parts.next().unwrap_or("").to_string();
    for part in parts {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            out.extend(first.to_uppercase());
            out.push_str(chars.as_str());
        }
    }
    out
}

pub fn codex_auth(auth: &str) -> &'static str {
    match auth {
        "oAuth" => "oauth",
        "bearerToken" => "token",
        "notLoggedIn" => "needs",
        _ => "none",
    }
}

pub fn codex_state(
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
        None if error.is_some() => ("failed", error),
        None if status["serverInfo"].is_object() => ("ok", count),
        None => ("failed", Some("did not start".to_string())),
    }
}

pub fn codex_rows(config: &[CodexServer], status: Result<&[Value], &str>) -> Rows {
    let failed = status.err().map(|e| format!("live check failed: {e}"));
    let status = status.ok();
    let find = |name: &str| status.and_then(|all| all.iter().find(|s| s["name"] == name));
    let mut rows: Rows = config
        .iter()
        .map(|server| {
            let (state, detail) = codex_state(server.enabled, &server.auth, find(&server.name));
            let detail = detail.or_else(|| failed.clone().filter(|_| server.enabled));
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
        rows.push((name.to_string(), row_with(state, false, Some(auth), detail)));
    }
    rows
}

pub fn codex_status(bin: &Path, dir: &Path) -> Result<Vec<Value>, String> {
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

pub fn tool_sizes(status: &[Value]) -> serde_json::Map<String, Value> {
    status
        .iter()
        .filter_map(|server| {
            let name = server["name"].as_str()?;
            let tools = server["tools"].as_object().filter(|t| !t.is_empty())?;
            let bytes: usize = tools.values().map(|t| t.to_string().len()).sum();
            let names: usize = tools.keys().map(|k| k.len() + 1).sum();
            Some((
                name.to_string(),
                json!({ "tools": tools.len(), "bytes": bytes, "names": names }),
            ))
        })
        .collect()
}

pub const SIZES: &str = "mcp-tool-sizes.json";
pub const SIZES_VERSION: u64 = 2;
pub static SIZES_LOCK: Mutex<()> = Mutex::new(());

pub fn current_sizes(saved: Option<Value>) -> serde_json::Map<String, Value> {
    let Some(saved) = saved.filter(|v| v["version"].as_u64() == Some(SIZES_VERSION)) else {
        return serde_json::Map::new();
    };
    saved["servers"]
        .as_object()
        .map(|servers| {
            servers
                .iter()
                .filter(|(_, size)| size["names"].is_u64() && size["bytes"].is_u64())
                .map(|(name, size)| (name.clone(), size.clone()))
                .collect()
        })
        .unwrap_or_default()
}

pub fn keep_sizes(status: &[Value]) {
    let found = tool_sizes(status);
    let Ok(dir) = state_dir() else { return };
    if found.is_empty() {
        return;
    }
    let _lock = SIZES_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let path = dir.join(SIZES);
    let mut all = current_sizes(load(&path));
    all.extend(found);
    let saved = json!({ "version": SIZES_VERSION, "servers": all });
    let _ = save_with(&path, &saved.to_string(), None);
}

pub fn sizes_json() -> Result<String, String> {
    Ok(Value::Object(current_sizes(load(&state_dir()?.join(SIZES)))).to_string())
}
