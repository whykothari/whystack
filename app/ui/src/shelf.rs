use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const SKILLS: &str = "skills-registry";
const MCP: &str = "mcp-registry";

pub fn on(stack: &Path) -> bool {
    stack.join(SKILLS).is_dir()
}

fn safe(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

pub fn names_in(text: &str, key: &str) -> Vec<String> {
    toml::from_str::<toml::Table>(text)
        .ok()
        .and_then(|t| {
            t.get(key).and_then(toml::Value::as_array).map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str())
                    .filter(|n| safe(n))
                    .map(str::to_string)
                    .collect()
            })
        })
        .unwrap_or_default()
}

fn add_names(out: &mut Vec<String>, names: Vec<String>) {
    for name in names {
        if !out.contains(&name) {
            out.push(name);
        }
    }
}

pub fn config_files(stack: &Path, role: &str) -> Vec<PathBuf> {
    let dir = stack.join("roles").join(role).join("config");
    let own = dir.join(format!("{role}.toml"));
    let mut files: Vec<PathBuf> = fs::read_dir(&dir)
        .map(|e| {
            e.flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "toml") && *p != own)
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    if own.is_file() {
        files.insert(0, own);
    }
    files
}

pub fn listed(stack: &Path, role: &str) -> Vec<String> {
    let mut out = Vec::new();
    for file in config_files(stack, role) {
        add_names(
            &mut out,
            names_in(&fs::read_to_string(&file).unwrap_or_default(), "skills"),
        );
    }
    out
}

pub fn skill_dirs(stack: &Path, role: &str) -> Vec<PathBuf> {
    if on(stack) {
        return listed(stack, role)
            .into_iter()
            .map(|name| stack.join(SKILLS).join(name))
            .filter(|dir| dir.join("SKILL.md").is_file())
            .collect();
    }
    let mut dirs: Vec<PathBuf> = fs::read_dir(stack.join("roles").join(role).join("skills"))
        .map(|e| {
            e.flatten()
                .map(|e| e.path())
                .filter(|p| p.join("SKILL.md").is_file())
                .collect()
        })
        .unwrap_or_default();
    dirs.sort();
    dirs
}

pub fn real_path(stack: &Path, path: &str) -> String {
    let parts: Vec<&str> = path.split('/').collect();
    match parts.as_slice() {
        ["roles", _, "skills", skill, rest @ ..] if on(stack) => {
            [&[SKILLS, *skill][..], rest].concat().join("/")
        }
        _ => path.to_string(),
    }
}

pub fn with_role_copies(files: Vec<Value>) -> Vec<Value> {
    let path_of = |f: &Value| f["path"].as_str().unwrap_or_default().to_string();
    if !files
        .iter()
        .any(|f| path_of(f).starts_with(&format!("{SKILLS}/")))
    {
        return files;
    }
    let mut lists: BTreeMap<String, (Vec<String>, Vec<String>)> = BTreeMap::new();
    let mut servers: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for file in &files {
        let path = path_of(file);
        let parts: Vec<&str> = path.split('/').collect();
        if let ["roles", role, "config", name] = parts.as_slice()
            && let Some(stem) = name.strip_suffix(".toml")
        {
            let text = file["text"].as_str().unwrap_or_default();
            let names = names_in(text, "skills");
            let entry = lists.entry((*role).to_string()).or_default();
            if stem == *role {
                add_names(&mut entry.0, names);
            } else {
                add_names(&mut entry.1, names);
            }
            add_names(
                servers.entry((*role).to_string()).or_default(),
                names_in(text, "mcp"),
            );
        }
    }
    let mut out: Vec<Value> = files
        .iter()
        .filter(|f| {
            let path = path_of(f);
            let parts: Vec<&str> = path.split('/').collect();
            !matches!(parts.as_slice(), ["roles", _, "skills", ..])
        })
        .cloned()
        .collect();
    for (role, names) in servers {
        let mut merged = serde_json::Map::new();
        for name in names {
            let path = format!("{MCP}/{name}.json");
            if let Some(file) = files.iter().find(|f| path_of(f) == path)
                && let Ok(value) =
                    serde_json::from_str::<Value>(file["text"].as_str().unwrap_or_default())
                && let Some(server) = value["mcpServers"].get(&name)
            {
                merged.insert(name, server.clone());
            }
        }
        if !merged.is_empty() {
            let text =
                serde_json::to_string_pretty(&json!({ "mcpServers": merged })).unwrap_or_default();
            out.retain(|f| path_of(f) != format!("roles/{role}/mcp.json"));
            out.push(json!({ "path": format!("roles/{role}/mcp.json"), "text": text + "\n" }));
        }
    }
    for (role, (own, profiles)) in lists {
        let mut names = own;
        add_names(&mut names, profiles);
        for name in names {
            let from = format!("{SKILLS}/{name}/");
            for file in &files {
                if let Some(rest) = path_of(file).strip_prefix(&from) {
                    out.push(json!({
                        "path": format!("roles/{role}/skills/{name}/{rest}"),
                        "text": file["text"],
                    }));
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
    fn reads_only_safe_names() {
        let names = names_in("skills = [\"a\", \"../b\", \".c\", \"d-1\"]\n", "skills");
        assert_eq!(names, vec!["a", "d-1"]);
    }

    #[test]
    fn maps_a_role_skill_to_the_shelf() {
        let dir = std::env::temp_dir().join(format!("shelf-{}", std::process::id()));
        fs::create_dir_all(dir.join(SKILLS)).unwrap();
        assert_eq!(
            real_path(&dir, "roles/r/skills/x/SKILL.md"),
            "skills-registry/x/SKILL.md"
        );
        assert_eq!(
            real_path(&dir, "roles/r/config/r.toml"),
            "roles/r/config/r.toml"
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn shows_the_listed_skills_under_each_role() {
        let files = vec![
            json!({ "path": "roles/r/config/r.toml", "text": "skills = [\"a\"]\n" }),
            json!({ "path": "roles/r/config/p.toml", "text": "skills = [\"b\"]\n" }),
            json!({ "path": "roles/r/skills/old/SKILL.md", "text": "x" }),
            json!({ "path": "skills-registry/a/SKILL.md", "text": "A" }),
            json!({ "path": "skills-registry/b/SKILL.md", "text": "B" }),
            json!({ "path": "skills-registry/c/SKILL.md", "text": "C" }),
        ];
        let out = with_role_copies(files);
        let paths: Vec<&str> = out.iter().filter_map(|f| f["path"].as_str()).collect();
        assert!(paths.contains(&"roles/r/skills/a/SKILL.md"));
        assert!(paths.contains(&"roles/r/skills/b/SKILL.md"));
        assert!(!paths.contains(&"roles/r/skills/c/SKILL.md"));
        assert!(!paths.contains(&"roles/r/skills/old/SKILL.md"));
        assert!(paths.contains(&"skills-registry/c/SKILL.md"));
    }

    #[test]
    fn shows_the_listed_servers_of_each_role() {
        let files = vec![
            json!({ "path": "roles/r/config/r.toml", "text": "mcp = [\"s\"]\n" }),
            json!({ "path": "skills-registry/a/SKILL.md", "text": "A" }),
            json!({ "path": "mcp-registry/s.json", "text": "{\"mcpServers\":{\"s\":{\"command\":\"x\"}}}" }),
        ];
        let out = with_role_copies(files);
        let mcp = out
            .iter()
            .find(|f| f["path"] == "roles/r/mcp.json")
            .and_then(|f| f["text"].as_str())
            .unwrap();
        let value: Value = serde_json::from_str(mcp).unwrap();
        assert_eq!(value["mcpServers"]["s"]["command"], "x");
    }
}
