use serde_json::{Map, Value, json};

pub fn text(value: &Value, limit: usize) -> String {
    value.as_str().unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ").chars().take(limit).collect()
}

pub fn https(value: &Value) -> Option<String> {
    value
        .as_str()
        .filter(|u| u.starts_with("https://") && u.len() <= 2048 && !u.contains(char::is_whitespace))
        .map(str::to_string)
}

fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.to_lowercase().chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_end_matches('-').chars().take(48).collect::<String>().trim_end_matches('-').to_string()
}

fn short_name(id: &str, title: &str) -> String {
    let generic = ["mcp", "server", "mcp-server", "remote", "api"];
    let last = slug(id.rsplit('/').next().unwrap_or(id));
    if !last.is_empty() && !generic.contains(&last.as_str()) {
        return last;
    }
    let from_title = slug(title);
    if !from_title.is_empty() {
        return from_title;
    }
    let space = id.split('/').next().unwrap_or(id);
    let label = space.split('.').nth(1).unwrap_or(space);
    let name = slug(label);
    if name.is_empty() { "server".to_string() } else { name }
}

fn env_name(text: &str) -> String {
    let name: String =
        text.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_uppercase() } else { '_' }).collect();
    if name.starts_with(|c: char| c.is_ascii_digit()) { format!("_{name}") } else { name }
}

fn fill_refs(value: &str, inputs: &mut Vec<Value>, secret: bool, about: &str) -> String {
    let mut out = String::new();
    let mut rest = value;
    while let Some(open) = rest.find('{') {
        let Some(close) = rest[open..].find('}') else {
            break;
        };
        let var = env_name(&rest[open + 1..open + close]);
        out.push_str(&rest[..open]);
        out.push_str(&format!("${{{var}}}"));
        if !inputs.iter().any(|i| i["name"] == var.as_str()) {
            inputs.push(json!({ "name": var, "secret": secret, "about": about }));
        }
        rest = &rest[open + close + 1..];
    }
    out.push_str(rest);
    out
}

fn remote(remotes: &[Value]) -> Option<(Value, Vec<Value>)> {
    let pick = remotes
        .iter()
        .filter(|r| https(&r["url"]).is_some_and(|u| !u.contains('{')))
        .find(|r| r["type"] == "streamable-http")
        .or_else(|| {
            remotes.iter().find(|r| r["type"] == "sse" && https(&r["url"]).is_some_and(|u| !u.contains('{')))
        })?;
    let mut inputs = Vec::new();
    let mut headers = Map::new();
    for header in pick["headers"].as_array().into_iter().flatten() {
        let name = text(&header["name"], 80);
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            continue;
        }
        let secret = header["isSecret"] == true;
        let about = text(&header["description"], 200);
        let value = match header["value"].as_str() {
            Some(v) if v.contains('{') => fill_refs(&text(&header["value"], 200), &mut inputs, secret, &about),
            Some(v) if !secret => v.chars().take(200).collect(),
            _ => {
                let var = env_name(&name);
                inputs.push(json!({ "name": var, "secret": secret, "about": about }));
                format!("${{{var}}}")
            }
        };
        headers.insert(name, json!(value));
    }
    let mut definition = json!({ "type": pick["type"], "url": pick["url"] });
    if !headers.is_empty() {
        definition["headers"] = Value::Object(headers);
    }
    Some((definition, inputs))
}

fn package(packages: &[Value]) -> Option<(Value, Vec<Value>)> {
    let pick = packages
        .iter()
        .find(|p| matches!(p["registryType"].as_str(), Some("npm" | "pypi")) && p["transport"]["type"] == "stdio")?;
    let id = text(&pick["identifier"], 200);
    let version = text(&pick["version"], 64);
    let safe = |t: &str| !t.is_empty() && t.chars().all(|c| c.is_ascii_alphanumeric() || "@/._-".contains(c));
    if !safe(&id) || !version.chars().all(|c| c.is_ascii_alphanumeric() || ".-+".contains(c)) {
        return None;
    }
    let mut args = match pick["registryType"].as_str() {
        Some("npm") => {
            vec![json!("-y"), json!(if version.is_empty() { id.clone() } else { format!("{id}@{version}") })]
        }
        _ => vec![json!(if version.is_empty() { id.clone() } else { format!("{id}=={version}") })],
    };
    for arg in pick["packageArguments"].as_array().into_iter().flatten() {
        let value = arg["value"].as_str().or_else(|| arg["default"].as_str());
        match (arg["type"].as_str(), value) {
            (Some("positional"), Some(v)) => args.push(json!(v)),
            (Some("named"), Some(v)) => {
                args.push(arg["name"].clone());
                args.push(json!(v));
            }
            _ if arg["isRequired"] == true => return None,
            _ => {}
        }
    }
    let mut inputs = Vec::new();
    let mut env = Map::new();
    for var in pick["environmentVariables"].as_array().into_iter().flatten() {
        let name = env_name(&text(&var["name"], 80));
        if name.is_empty() || var["isRequired"] != true && var["isSecret"] != true {
            continue;
        }
        inputs
            .push(json!({ "name": name, "secret": var["isSecret"] == true, "about": text(&var["description"], 200) }));
        env.insert(name.clone(), json!(format!("${{{name}}}")));
    }
    let command = if pick["registryType"] == "npm" { "npx" } else { "uvx" };
    let mut definition = json!({ "type": "stdio", "command": command, "args": args });
    if !env.is_empty() {
        definition["env"] = Value::Object(env);
    }
    Some((definition, inputs))
}

pub fn slim(entry: &Value) -> Option<Value> {
    let server = &entry["server"];
    let id = text(&server["name"], 200);
    if id.is_empty() {
        return None;
    }
    let title = text(&server["title"], 120);
    let remotes = server["remotes"].as_array().cloned().unwrap_or_default();
    let packages = server["packages"].as_array().cloned().unwrap_or_default();
    let (definition, inputs) = remote(&remotes).or_else(|| package(&packages))?;
    let icon = server["icons"].as_array().into_iter().flatten().find_map(|i| https(&i["src"]));
    let name = short_name(&id, &title);
    Some(json!({
        "id": id,
        "title": if title.is_empty() { name.clone() } else { title },
        "name": name,
        "description": text(&server["description"], 300),
        "website": server["websiteUrl"].as_str().and_then(|_| https(&server["websiteUrl"])),
        "remote": definition["type"] != "stdio",
        "definition": definition,
        "inputs": inputs,
        "iconSource": icon,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_a_server_from_its_id() {
        assert_eq!(short_name("com.notion/mcp", ""), "notion");
        assert_eq!(short_name("com.notion/mcp", "Notion MCP"), "notion-mcp");
        assert_eq!(short_name("io.github.x/Linear_Server", ""), "linear-server");
    }

    #[test]
    fn turns_header_values_into_references() {
        let remotes = vec![json!({ "type": "streamable-http", "url": "https://a.example/mcp",
            "headers": [{ "name": "Authorization", "value": "Bearer {api_key}", "isSecret": true }] })];
        let (definition, inputs) = remote(&remotes).unwrap();
        assert_eq!(definition["headers"]["Authorization"], "Bearer ${API_KEY}");
        assert_eq!(inputs[0]["name"], "API_KEY");
        assert_eq!(inputs[0]["secret"], true);
        assert!(remote(&[json!({ "type": "sse", "url": "http://a.example" })]).is_none());
    }

    #[test]
    fn builds_a_package_command() {
        let packages = vec![json!({ "registryType": "npm", "identifier": "@a/b", "version": "1.2.0",
            "transport": { "type": "stdio" },
            "environmentVariables": [{ "name": "B_TOKEN", "isSecret": true }, { "name": "OPTIONAL" }] })];
        let (definition, inputs) = package(&packages).unwrap();
        assert_eq!(definition["args"], json!(["-y", "@a/b@1.2.0"]));
        assert_eq!(definition["env"]["B_TOKEN"], "${B_TOKEN}");
        assert_eq!(inputs.len(), 1);
        let shell = vec![json!({ "registryType": "npm", "identifier": "a; rm", "transport": { "type": "stdio" } })];
        assert!(package(&shell).is_none());
    }
}
