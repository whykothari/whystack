use super::*;
use crate::updates::enqueue_command;

pub(crate) fn enqueue_install(id: &str) -> Result<String, String> {
    if !valid_id(id) {
        return Err("invalid ACP id".to_string());
    }
    let saved = registry(None)?;
    let agent = saved["agents"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|a| a["id"] == id)
        .ok_or_else(|| format!("no ACP agent named {id}"))?;
    let name = agent["name"].as_str().unwrap_or(id);
    let command = command(agent).ok_or_else(|| format!("whystack cannot install {name}"))?;
    enqueue_command(&format!("acp-{id}"), name, &command)
}
