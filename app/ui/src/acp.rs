//! The ACP registry: the public list of agents that speak the Agent Client Protocol.
//! The page only reads it. It installs nothing from it.

use crate::mac::state_dir;
use crate::providers::{PROVIDERS, run_capped, save, seconds_now};
use serde_json::{Value, json};
use std::fs;
use std::process::Command;
use std::time::Duration;

const REGISTRY_URL: &str = "https://cdn.agentclientprotocol.com/registry/v1/latest/registry.json";
/// The registry changes a few times a day, so a saved copy is good for this long.
const MAX_AGE: u64 = 24 * 60 * 60;
const MAX_AGENTS: usize = 512;
const MAX_BYTES: &str = "2097152";

fn valid_id(id: &str) -> bool {
    let mut chars = id.chars();
    id.len() <= 128
        && chars
            .next()
            .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "._-".contains(c))
}

/// The page links only to https pages, so a registry entry cannot give it a script link.
fn https(value: &Value) -> Value {
    match value.as_str() {
        Some(url) if url.starts_with("https://") && url.len() <= 2048 => json!(url),
        _ => Value::Null,
    }
}

fn text(value: &Value, limit: usize) -> String {
    value
        .as_str()
        .unwrap_or("")
        .trim()
        .chars()
        .take(limit)
        .collect()
}

/// Keeps only the fields that the page shows, each with a size limit.
fn slim(registry: &Value) -> Vec<Value> {
    registry["agents"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|agent| agent["id"].as_str().is_some_and(valid_id))
        .take(MAX_AGENTS)
        .map(|agent| {
            let id = text(&agent["id"], 128);
            let provider = PROVIDERS.iter().find(|p| p.acp == id).map(|p| p.id);
            let ways: Vec<&str> = ["binary", "npx", "uvx"]
                .into_iter()
                .filter(|way| !agent["distribution"][way].is_null())
                .collect();
            let authors: Vec<String> = agent["authors"]
                .as_array()
                .into_iter()
                .flatten()
                .take(4)
                .map(|a| text(a, 80))
                .collect();
            json!({
                "id": id,
                "name": text(&agent["name"], 160),
                "version": text(&agent["version"], 64),
                "description": text(&agent["description"], 300),
                "authors": authors,
                "license": text(&agent["license"], 64),
                "website": https(&agent["website"]),
                "repository": https(&agent["repository"]),
                "distribution": ways,
                "provider": provider,
            })
        })
        .collect()
}

fn fetch() -> Result<Vec<Value>, String> {
    let mut command = Command::new("curl");
    command.args([
        "-fsSL",
        "--proto",
        "=https",
        "--max-time",
        "20",
        "--max-filesize",
        MAX_BYTES,
        REGISTRY_URL,
    ]);
    let (ok, body) = run_capped(&mut command, Duration::from_secs(25))?;
    if !ok {
        return Err("cannot download the ACP registry".to_string());
    }
    let registry: Value =
        serde_json::from_str(&body).map_err(|e| format!("cannot read the ACP registry: {e}"))?;
    let agents = slim(&registry);
    if agents.is_empty() {
        return Err("the ACP registry lists no agents".to_string());
    }
    Ok(agents)
}

/// The saved copy when it is new enough. Else the page downloads the registry again.
/// When the download fails, the page shows the saved copy and says so.
pub fn registry_json(fresh: bool) -> Result<String, String> {
    let file = state_dir()?.join("acp-registry.json");
    let saved: Option<Value> = fs::read_to_string(&file)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok());
    let age = saved
        .as_ref()
        .and_then(|s| s["fetchedAt"].as_u64())
        .map(|at| seconds_now().saturating_sub(at));
    if let Some(saved) = &saved
        && !fresh
        && age.is_some_and(|a| a < MAX_AGE)
    {
        return Ok(saved.to_string());
    }
    match fetch() {
        Ok(agents) => {
            let mut result =
                json!({ "agents": agents, "fetchedAt": seconds_now(), "source": REGISTRY_URL });
            if let Err(e) = save(&file, &result.to_string()) {
                result["saveError"] = json!(e);
            }
            Ok(result.to_string())
        }
        Err(e) => match saved {
            Some(mut saved) => {
                saved["error"] = json!(e);
                Ok(saved.to_string())
            }
            None => Err(e),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_safe_fields() {
        let registry = json!({ "agents": [
            { "id": "muse-code", "name": "Muse Code", "version": "1.4.24", "authors": ["Meta"],
              "website": "https://dev.meta.ai/docs/muse-code", "repository": "javascript:alert(1)",
              "distribution": { "binary": {} } },
            { "id": "../bad", "name": "Bad" }
        ]});
        let agents = slim(&registry);
        assert_eq!(agents.len(), 1);
        assert_eq!(agents[0]["provider"], "muse");
        assert_eq!(agents[0]["repository"], Value::Null);
        assert_eq!(agents[0]["distribution"], json!(["binary"]));
    }
}
