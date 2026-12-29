use super::{SKILLS, add_names, names_in};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn path_of(file: &Value) -> &str {
    file["path"].as_str().unwrap_or_default()
}

pub fn with_role_copies(files: Vec<Value>) -> Vec<Value> {
    if !files.iter().any(|f| path_of(f).starts_with(&format!("{SKILLS}/"))) {
        return files;
    }
    let mut lists: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for file in &files {
        let path = path_of(file);
        let parts: Vec<&str> = path.split('/').collect();
        if let ["roles", role, mode, name] = parts.as_slice()
            && name.strip_suffix(".toml") == Some(*mode)
        {
            let text = file["text"].as_str().unwrap_or_default();
            let key = format!("{role}/{mode}");
            add_names(lists.entry(key).or_default(), names_in(text, "skills"));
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
    for (mode, names) in lists {
        for name in names {
            let from = format!("{SKILLS}/{name}/");
            for file in &files {
                if let Some(rest) = path_of(file).strip_prefix(&from) {
                    out.push(json!({ "path": format!("roles/{mode}/skills/{name}/{rest}"), "same": path_of(file) }));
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
            json!({ "path": "skills/a/SKILL.md", "text": "A" }),
            json!({ "path": "skills/b/SKILL.md", "text": "B" }),
            json!({ "path": "skills/c/SKILL.md", "text": "C" }),
        ];
        let out = with_role_copies(files);
        let paths: Vec<&str> = out.iter().filter_map(|f| f["path"].as_str()).collect();
        assert!(paths.contains(&"roles/r/r/skills/a/SKILL.md"));
        assert!(paths.contains(&"roles/r/p/skills/b/SKILL.md"));
        assert!(!paths.contains(&"roles/r/r/skills/b/SKILL.md"));
        assert!(!paths.contains(&"roles/r/r/skills/c/SKILL.md"));
        assert!(!paths.contains(&"roles/r/r/skills/old/SKILL.md"));
        assert!(paths.contains(&"skills/c/SKILL.md"));
        let copy = out.iter().find(|f| f["path"] == "roles/r/r/skills/a/SKILL.md").unwrap();
        assert_eq!(copy["same"], "skills/a/SKILL.md");
    }
}
