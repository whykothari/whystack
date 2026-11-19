//! MCP sign-in for one project, through the CLI of each agent. Each agent keeps its own tokens, so the page never sees one.

use crate::mac::project_dir;
use crate::providers::{PROVIDERS, find_bin, run_capped};
use crate::setup::home;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

/// `claude mcp list` connects to each server to check its health, so it can be slow.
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
    find_bin(agent).ok_or_else(|| format!("cannot find the {agent} CLI on this computer"))
}

/// One server as an agent sees it: its state, and whether it is remote, as only a remote server has a sign-in.
fn row(state: &str, remote: bool) -> Value {
    json!({ "state": state, "remote": remote })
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
            Some((name.trim().to_string(), row(state, remote)))
        })
        .collect()
}

/// Codex gives JSON with an auth_status for each server.
fn parse_codex(text: &str) -> Result<Rows, String> {
    let list: Vec<Value> =
        serde_json::from_str(text).map_err(|e| format!("cannot read codex mcp list: {e}"))?;
    Ok(list
        .iter()
        .filter_map(|server| {
            let name = server["name"].as_str()?.to_string();
            let remote = server["transport"]["type"].as_str() != Some("stdio");
            let state = match (server["enabled"].as_bool(), server["auth_status"].as_str()) {
                (Some(false), _) => "disabled",
                (_, Some("o_auth")) => "ok",
                (_, Some("not_logged_in")) => "needs_login",
                (_, Some("bearer_token")) => "token",
                _ => "no_login",
            };
            Some((name, row(state, remote)))
        })
        .collect())
}

fn list(agent: &str, dir: &Path) -> Result<Rows, String> {
    let bin = agent_bin(agent)?;
    let mut command = Command::new(bin);
    command.current_dir(dir).args(["mcp", "list"]);
    if agent == "codex" {
        command.arg("--json");
    }
    let (ok, text) = run_capped(&mut command, LIST_LIMIT)?;
    if !ok {
        return Err(format!("{agent} mcp list failed"));
    }
    let rows = if agent == "codex" {
        parse_codex(&text)?
    } else {
        parse_claude(&text)
    };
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
    Ok(rows)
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

/// "~" means the servers of your user, outside any project. Any other folder must be a project that whystack knows.
fn resolve(dir: &str) -> Result<PathBuf, String> {
    if dir == "~" {
        home().ok_or_else(|| "cannot find your home folder".to_string())
    } else {
        project_dir(dir)
    }
}

fn dir_from(value: &Value) -> Result<PathBuf, String> {
    resolve(value["dir"].as_str().ok_or("dir is missing")?)
}

/// The MCP servers of a project with the sign-in state in each agent. Both agents are read at the same time.
pub fn status_json(dir: &str) -> Result<String, String> {
    let dir = resolve(dir)?;
    let agents: Vec<&str> = PROVIDERS.iter().filter(|p| p.mcp).map(|p| p.id).collect();
    let results: Vec<(&str, Result<Rows, String>)> = thread::scope(|scope| {
        let handles: Vec<_> = agents
            .iter()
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
    let mut servers: Vec<(String, serde_json::Map<String, Value>)> = Vec::new();
    let mut errors = serde_json::Map::new();
    for (agent, result) in results {
        match result {
            Ok(rows) => {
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
                errors.insert(agent.to_string(), json!(e));
            }
        }
    }
    servers.sort_by(|a, b| a.0.cmp(&b.0));
    let servers: Vec<Value> = servers
        .into_iter()
        .map(|(name, mut agents)| {
            agents.insert("name".to_string(), json!(name));
            Value::Object(agents)
        })
        .collect();
    Ok(
        json!({ "agents": agents, "servers": servers, "errors": errors, "jobs": jobs_for(&dir) })
            .to_string(),
    )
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
        assert_eq!(rows[0].1, row("needs_login", true));
        assert_eq!(rows[1].1, row("ok", false));
        assert_eq!(rows[2].1, row("pending", true));
        assert_eq!(rows[3].1, row("needs_login", true));
    }

    #[test]
    fn reads_codex_list() {
        let text = r#"[{"name":"linear","enabled":true,"auth_status":"not_logged_in","transport":{"type":"streamable_http"}},
            {"name":"pencil","enabled":true,"auth_status":"unsupported","transport":{"type":"stdio"}},
            {"name":"old","enabled":false,"auth_status":"o_auth","transport":{"type":"streamable_http"}}]"#;
        let rows = parse_codex(text).unwrap();
        assert_eq!(rows[0].1, row("needs_login", true));
        assert_eq!(rows[1].1, row("no_login", false));
        assert_eq!(rows[2].1, row("disabled", true));
    }
}
