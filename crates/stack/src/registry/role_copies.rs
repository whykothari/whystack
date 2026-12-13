use super::{MCP, SKILLS, add_names, names_in};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

fn path_of(file: &Value) -> String {
    file["path"].as_str().unwrap_or_default().to_string()
}

fn mode_servers(files: &[Value], names: Vec<String>) -> Map<String, Value> {
    let mut merged = Map::new();
    for name in names {
        let path = format!("{MCP}/{name}.json");
        if let Some(file) = files.iter().find(|f| path_of(f) == path)
            && let Ok(value) = serde_json::from_str::<Value>(file["text"].as_str().unwrap_or_default())
            && let Some(server) = value["mcpServers"].get(&name)
        {
            merged.insert(name, server.clone());
        }
    }
    merged
}

pub fn with_role_copies(files: Vec<Value>) -> Vec<Value> {
    if !files.iter().any(|f| path_of(f).starts_with(&format!("{SKILLS}/"))) {
        return files;
    }
    let mut lists: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut servers: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for file in &files {
        let path = path_of(file);
        let parts: Vec<&str> = path.split('/').collect();
        if let ["roles", role, mode, name] = parts.as_slice()
            && name.strip_suffix(".toml") == Some(*mode)
        {
            let text = file["text"].as_str().unwrap_or_default();
            let key = format!("{role}/{mode}");
            add_names(lists.entry(key.clone()).or_default(), names_in(text, "skills"));
            add_names(servers.entry(key).or_default(), names_in(text, "mcp"));
        }
    }
    let mut out: Vec<Value> = files
        .iter()
        .filter(|f| {
            let path = path_of(f);
            let parts: Vec<&str> = path.split('/').collect();
            !matches!(parts.as_slice(), ["roles", _, _, "skills", ..])
        })
        .cloned()
        .collect();
    for (mode, names) in servers {
        let merged = mode_servers(&files, names);
        if !merged.is_empty() {
            let text = serde_json::to_string_pretty(&json!({ "mcpServers": merged })).unwrap_or_default();
            out.retain(|f| path_of(f) != format!("roles/{mode}/mcp.json"));
            out.push(json!({ "path": format!("roles/{mode}/mcp.json"), "text": text + "\n" }));
        }
    }
    for (mode, names) in lists {
        for name in names {
            let from = format!("{SKILLS}/{name}/");
            for file in &files {
                if let Some(rest) = path_of(file).strip_prefix(&from) {
                    out.push(json!({ "path": format!("roles/{mode}/skills/{name}/{rest}"), "text": file["text"] }));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_the_listed_skills_under_each_mode() {
        let files = vec![
            json!({ "path": "roles/r/r/r.toml", "text": "skills = [\"a\"]\n" }),
            json!({ "path": "roles/r/p/p.toml", "text": "skills = [\"b\"]\n" }),
            json!({ "path": "roles/r/r/skills/old/SKILL.md", "text": "x" }),
            json!({ "path": "skills-registry/a/SKILL.md", "text": "A" }),
            json!({ "path": "skills-registry/b/SKILL.md", "text": "B" }),
            json!({ "path": "skills-registry/c/SKILL.md", "text": "C" }),
        ];
        let out = with_role_copies(files);
        let paths: Vec<&str> = out.iter().filter_map(|f| f["path"].as_str()).collect();
        assert!(paths.contains(&"roles/r/r/skills/a/SKILL.md"));
        assert!(paths.contains(&"roles/r/p/skills/b/SKILL.md"));
        assert!(!paths.contains(&"roles/r/r/skills/b/SKILL.md"));
        assert!(!paths.contains(&"roles/r/r/skills/c/SKILL.md"));
        assert!(!paths.contains(&"roles/r/r/skills/old/SKILL.md"));
        assert!(paths.contains(&"skills-registry/c/SKILL.md"));
    }

    #[test]
    fn shows_the_listed_servers_of_each_mode() {
        let files = vec![
            json!({ "path": "roles/r/r/r.toml", "text": "mcp = [\"s\"]\n" }),
            json!({ "path": "skills-registry/a/SKILL.md", "text": "A" }),
            json!({ "path": "mcp-registry/s.json", "text": "{\"mcpServers\":{\"s\":{\"command\":\"x\"}}}" }),
        ];
        let out = with_role_copies(files);
        let mcp = out.iter().find(|f| f["path"] == "roles/r/r/mcp.json").and_then(|f| f["text"].as_str()).unwrap();
        let value: Value = serde_json::from_str(mcp).unwrap();
        assert_eq!(value["mcpServers"]["s"]["command"], "x");
    }
}
