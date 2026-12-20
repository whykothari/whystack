use super::project_mcp::Format::{self, *};
use crate::utils::secret_values::{secret_at, secret_word};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use whystack_base::encryption::is_sealed;
use whystack_providers::mcp_servers::sync::only_reference;
use whystack_stack::mcp_servers::server_ok;

fn variable(key: &str) -> String {
    key.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_uppercase() } else { '_' }).collect()
}

fn reference(format: Format, muse: bool, key: &str) -> String {
    match format {
        VsCode | Cursor => format!("${{env:{key}}}"),
        OpenCode => format!("{{env:{key}}}"),
        Shared if muse => format!("${{{key}:-}}"),
        _ => format!("${{{key}}}"),
    }
}

fn valid(key: &str) -> bool {
    key.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn expand(text: &str, vars: &mut BTreeSet<String>, format: Format, muse: bool) -> Option<String> {
    let mut rest = text;
    let mut out = String::new();
    while let Some((before, after)) = rest.split_once("${") {
        out.push_str(before);
        let (key, tail) = after.split_once('}')?;
        let key = key.split_once(":-").map_or(key, |(k, _)| k);
        let key = key.strip_prefix("env:").or_else(|| key.strip_prefix("input:")).unwrap_or(key);
        if !valid(key) {
            return None;
        }
        vars.insert(key.into());
        out.push_str(&reference(format, muse, key));
        rest = tail;
    }
    out.push_str(rest);
    Some(out)
}

pub(super) fn prepare(
    format: Format,
    muse: bool,
    name: &str,
    mut server: Value,
) -> Result<(Value, BTreeSet<String>), String> {
    let invalid = || format!("check the MCP definition for {name}. Use environment variables for credentials");
    let mut vars = BTreeSet::new();
    for field in ["env", "headers"] {
        let Some(values) = server.get_mut(field) else { continue };
        if is_sealed(values) {
            return Err(invalid());
        }
        for (key, value) in values.as_object_mut().ok_or_else(invalid)? {
            let text = value.as_str().unwrap_or_default();
            let secret = is_sealed(value)
                || secret_at(&json!([key]), value).is_some()
                || secret_word(text)
                || ["sk-", "ghp_", "github_pat_", "xoxb-"].iter().any(|p| text.starts_with(p));
            let bare = text.strip_prefix("Bearer ").unwrap_or(text);
            let single =
                bare.strip_prefix("${").and_then(|v| v.strip_suffix('}')).is_some_and(|v| !v.contains(['{', '}']));
            if single {
                *value = json!(expand(text, &mut vars, format, muse).ok_or_else(invalid)?);
            } else if secret || text.contains("${") {
                let var = if field == "env" { key.clone() } else { variable(key) };
                if !valid(&var) {
                    return Err(invalid());
                }
                *value = json!(reference(format, muse, &var));
                vars.insert(var);
            }
        }
    }
    if let Some(url) = server.get_mut("url") {
        let text = url.as_str().ok_or_else(invalid)?;
        if text.split_once('?').is_some_and(|(_, query)| {
            query.split('&').any(|p| !p.split_once('=').is_some_and(|(_, v)| only_reference(v)))
        }) {
            return Err(invalid());
        }
        *url = json!(expand(text, &mut vars, format, muse).ok_or_else(invalid)?);
    }
    if !server_ok(name, &server) || secret_at(&json!(["args"]), &server["args"]).is_some() {
        return Err(invalid());
    }
    Ok((server, vars))
}
