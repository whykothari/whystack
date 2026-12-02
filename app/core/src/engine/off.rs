use super::*;
use crate::stack::rules::strings;

fn names(list: &[String]) -> String {
    list.join(", ")
}

fn minus(want: &[String], have: &[String]) -> Vec<String> {
    want.iter().filter(|n| !have.contains(n)).cloned().collect()
}

pub fn claude_off(ctx: &mut Ctx, dir: &Path, off: &[String]) -> Vec<String> {
    if off.is_empty() {
        return Vec::new();
    }
    let file = ctx.env.claude_json();
    if !ctx.view.exists(&file) {
        ctx.say(format!(
            "warning: Claude has no {} yet, so it does not leave {} off. Start Claude once, then run again",
            short(&file),
            names(off)
        ));
        return Vec::new();
    }
    let Ok(Some(mut value)) = ctx.read_json(&file) else {
        ctx.say(format!(
            "warning: {} is not valid JSON, so Claude does not leave the servers off",
            short(&file)
        ));
        return Vec::new();
    };
    let d = dir.display().to_string();
    let have = strings(&value["projects"][&d]["disabledMcpServers"]);
    let add = minus(off, &have);
    if add.is_empty() {
        return Vec::new();
    }
    let mut all = have;
    all.extend(add.iter().cloned());
    jsonpath::set(
        &mut value,
        &["projects".into(), d, "disabledMcpServers".into()],
        json!(all),
    );
    if ctx.write_json(&file, &value).is_err() {
        ctx.say(format!("warning: whystack could not write {}", short(&file)));
        return Vec::new();
    }
    ctx.say(format!(
        "Claude leaves these MCP servers off in {}: {}",
        short(dir),
        names(&add)
    ));
    add
}

pub fn copilot_off(ctx: &mut Ctx, dir: &Path, off: &[String]) -> Vec<String> {
    if off.is_empty() {
        return Vec::new();
    }
    let file = dir.join(crate::modediff::COPILOT);
    let value = match ctx.read_json(&file) {
        Ok(v) => v,
        Err(_) => {
            ctx.say(format!(
                "warning: {} is not valid JSON, so Copilot CLI does not leave the servers off",
                short(&file)
            ));
            return Vec::new();
        }
    };
    let have = value
        .as_ref()
        .map(|v| strings(&v["disabledMcpServers"]))
        .unwrap_or_default();
    let add = minus(off, &have);
    if add.is_empty() {
        return Vec::new();
    }
    let mut value = value.unwrap_or(json!({}));
    let mut all = have;
    all.extend(add.iter().cloned());
    value["disabledMcpServers"] = json!(all);
    if ctx.write_json(&file, &value).is_err() {
        ctx.say(format!("warning: whystack could not write {}", short(&file)));
        return Vec::new();
    }
    ctx.say(format!(
        "Copilot CLI leaves these MCP servers off in {}: {}",
        short(dir),
        names(&add)
    ));
    add
}

pub fn cursor_off(ctx: &mut Ctx, dir: &Path, off: &[String]) -> Vec<String> {
    if off.is_empty() || !ctx.env.cursor_base().is_dir() {
        return Vec::new();
    }
    let file = ctx.env.cursor_file(dir);
    let value = match ctx.read_json(&file) {
        Ok(Some(v)) if v.is_array() => Some(v),
        Ok(None) => None,
        _ => {
            ctx.say(format!(
                "warning: {} is not a JSON list, so the Cursor CLI does not leave the servers off",
                short(&file)
            ));
            return Vec::new();
        }
    };
    let have = value.as_ref().map(strings).unwrap_or_default();
    let add = minus(off, &have);
    if add.is_empty() {
        return Vec::new();
    }
    let mut all = have;
    all.extend(add.iter().cloned());
    let text = pretty(&json!(all));
    let mode = if value.is_some() { 0o600 } else { 0o644 };
    if ctx.view.write_mode(&file, &text, mode).is_err() {
        ctx.say(format!("warning: whystack could not write {}", short(&file)));
        return Vec::new();
    }
    ctx.say(format!(
        "The Cursor CLI leaves these MCP servers off in {}: {}",
        short(dir),
        names(&add)
    ));
    add
}

pub fn plain_url(def: &Value) -> bool {
    let Some(map) = def.as_object() else {
        return false;
    };
    if map.keys().any(|k| !["type", "command", "url"].contains(&k.as_str())) {
        return false;
    }
    let url = def["url"].as_str().unwrap_or("");
    if url.contains(['?', '@', '#']) {
        return false;
    }
    let rest = match url.find("://") {
        Some(i)
            if url[..i].chars().next().is_some_and(|c| c.is_ascii_alphabetic())
                && url[..i]
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c)) =>
        {
            &url[i + 3..]
        }
        _ => url,
    };
    let path = rest.find('/').map_or("", |i| &rest[i..]);
    let path = path.trim_end_matches('/');
    ["", "/mcp", "/sse", "/mcp/sse", "/v1/mcp", "/v1/sse", "/mcp/v1"].contains(&path)
}

pub fn claude_add(ctx: &mut Ctx, dir: &Path, server: &str, def: &Value) -> bool {
    let text = def.to_string();
    let args = ["mcp", "add-json", "--scope", "local", server, "-"];
    if ctx.claude(Some(dir), &args, Some(&text)) {
        return true;
    }
    if plain_url(def) {
        let args = ["mcp", "add-json", "--scope", "local", server, text.as_str()];
        if ctx.claude(Some(dir), &args, None) {
            return true;
        }
    }
    ctx.say(format!(
        "Claude did not read the MCP server {server} on stdin. It can hold a secret, so run whystack mode from a terminal to add it"
    ));
    false
}

pub fn claude_remove(ctx: &mut Ctx, dir: &Path, server: &str) -> bool {
    ctx.claude(Some(dir), &["mcp", "remove", "--scope", "local", server], None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_a_plain_url() {
        assert!(plain_url(
            &json!({ "type": "http", "url": "https://mcp.example.com/mcp" })
        ));
        assert!(!plain_url(
            &json!({ "type": "http", "url": "https://mcp.example.com/s/tok3n/mcp" })
        ));
        assert!(!plain_url(
            &json!({ "command": "x", "env": { "K": "v" } })
        ));
    }
}
