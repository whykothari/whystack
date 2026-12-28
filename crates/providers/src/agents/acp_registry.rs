use crate::agents::{AGENTS, Install, load, save, seconds_now};
use plan::{Binary, PLATFORM, ROOT, Way, https, package, steps, way};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::Duration;
use whystack_base::whystack_folders::state_dir;
use whystack_stack::find_stack::{home, short};

mod binary;
mod found;
mod install;
mod plan;
#[cfg(test)]
mod tests;

pub(crate) use found::found_rows;
pub(crate) use install::enqueue_install;

const REGISTRY_URL: &str = "https://cdn.agentclientprotocol.com/registry/v1/latest/registry.json";
const MAX_AGE: u64 = 24 * 60 * 60;
const MAX_AGENTS: usize = 512;
const MAX_BYTES: u64 = 2_097_152;

fn valid_id(id: &str) -> bool {
    let mut chars = id.chars();
    !id.contains("..")
        && id.len() <= 128
        && chars.next().is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "._-".contains(c))
}

fn company(authors: &[String], fallback: &str) -> String {
    let first = authors.first().map_or("", String::as_str);
    let mut name = first.split(['<', '(']).next().unwrap_or("").trim();
    if name.contains('@') {
        let before = name.split('@').next().unwrap_or("");
        name = before.rsplit_once(char::is_whitespace).map_or("", |(base, _)| base);
    }
    loop {
        name = name.trim_end_matches([' ', ',', '.']);
        let Some((base, suffix)) = name.rsplit_once([' ', ',']) else { break };
        if !matches!(
            suffix.to_ascii_lowercase().as_str(),
            "inc"
                | "incorporated"
                | "llc"
                | "ltd"
                | "limited"
                | "corp"
                | "corporation"
                | "gmbh"
                | "co"
                | "plc"
                | "pbc"
                | "pty"
        ) {
            break;
        }
        name = base;
    }
    if name.is_empty() {
        return fallback.to_string();
    }
    AGENTS.iter().find(|a| a.company.eq_ignore_ascii_case(name)).map_or(name, |a| a.company).to_string()
}

fn text(value: &Value, limit: usize) -> String {
    value.as_str().unwrap_or("").trim().chars().take(limit).collect()
}

fn slim(registry: &Value) -> Vec<Value> {
    registry["agents"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|agent| agent["id"].as_str().is_some_and(valid_id))
        .take(MAX_AGENTS)
        .map(|agent| {
            let id = text(&agent["id"], 128);
            let provider = AGENTS.iter().find(|p| p.acp == id).map(|p| p.id);
            let ways: Vec<&str> =
                ["binary", "npx", "uvx"].into_iter().filter(|way| !agent["distribution"][way].is_null()).collect();
            let authors: Vec<String> =
                agent["authors"].as_array().into_iter().flatten().take(4).map(|a| text(a, 80)).collect();
            let name = text(&agent["name"], 160);
            let dist = &agent["distribution"];
            let spec = |key: &str| dist[key]["package"].as_str().filter(|s| package(s, key == "npx").is_some());
            let binary = Binary::read(&dist["binary"][PLATFORM])
                .map(|b| json!({"archive": b.url, "cmd": b.cmd, "sha256": b.sha}));
            json!({
                "id": id,
                "company": company(&authors, &name),
                "npx": spec("npx"), "binary": binary, "uvx": spec("uvx"),
                "name": name,
                "version": text(&agent["version"], 64),
                "description": text(&agent["description"], 300),
                "authors": authors,
                "license": text(&agent["license"], 64),
                "website": https(&agent["website"]),
                "distribution": ways,
                "provider": provider,
            })
        })
        .collect()
}

fn fetch() -> Result<Vec<Value>, String> {
    let body = whystack_base::web_request::get_text(REGISTRY_URL, MAX_BYTES, Duration::from_secs(20))
        .map_err(|e| format!("cannot download the ACP registry: {e}"))?;
    let registry: Value = serde_json::from_str(&body).map_err(|e| format!("cannot read the ACP registry: {e}"))?;
    let agents = slim(&registry);
    if agents.is_empty() {
        return Err("the ACP registry lists no agents".to_string());
    }
    Ok(agents)
}

const FORMAT: u64 = 2;

fn file() -> Result<PathBuf, String> {
    Ok(state_dir()?.join("acp-registry.json"))
}

fn saved() -> Option<Value> {
    load(&file().ok()?).filter(|v| v["format"] == FORMAT && v["agents"].is_array() && v["platform"] == PLATFORM)
}

fn registry(max_age: Option<u64>) -> Result<Value, String> {
    let file = file()?;
    let saved = saved();
    if let Some(data) = &saved {
        let age = seconds_now().saturating_sub(data["fetchedAt"].as_u64().unwrap_or(0));
        if max_age.is_none_or(|limit| age < limit) {
            return Ok(data.clone());
        }
    }
    match fetch() {
        Ok(agents) => {
            let mut result =
                json!({ "format": FORMAT, "platform": PLATFORM, "agents": agents, "fetchedAt": seconds_now() });
            if let Err(e) = save(&file, &result.to_string()) {
                result["saveError"] = json!(e);
            }
            Ok(result)
        }
        Err(e) => match saved {
            Some(mut saved) => {
                saved["error"] = json!(e);
                Ok(saved)
            }
            None => Err(e),
        },
    }
}

pub fn registry_json(fresh: bool) -> Result<String, String> {
    let mut result = registry(Some(if fresh { 0 } else { MAX_AGE }))?;
    describe(&mut result, &found::Scan::new()?);
    Ok(result.to_string())
}

fn describe(result: &mut Value, scan: &found::Scan) {
    for agent in result["agents"].as_array_mut().into_iter().flatten() {
        let plan = way(agent).map(|w| steps(agent["id"].as_str().unwrap_or_default(), w)).unwrap_or_default();
        agent["installable"] = json!(!plan.is_empty());
        agent["steps"] = json!(plan);
        agent["installed"] = json!(scan.locate(agent).is_some());
        if let Some(fields) = agent.as_object_mut() {
            for key in ["npx", "binary", "uvx"] {
                fields.remove(key);
            }
        }
    }
}
