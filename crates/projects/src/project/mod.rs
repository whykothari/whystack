mod find_top;
mod refuse_links;
mod sub_projects;

pub use find_top::*;
pub use refuse_links::*;
pub use sub_projects::*;

use crate::mode_record::Owned;
use whystack_stack::repo;
use whystack_stack::find_stack::short;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

pub struct Project {
    pub dir: PathBuf,
    pub role: String,
    pub row: Owned,
    pub worktree: Option<PathBuf>,
}

pub fn mode_of(dir: &Path) -> Option<String> {
    projects()
        .ok()?
        .into_iter()
        .find(|p| p.dir == dir)
        .map(|p| p.role)
}

pub fn projects() -> Result<Vec<Project>, String> {
    let db = whystack_base::database::open()?;
    let mut list: Vec<Project> = crate::mode_record::all(&db)?
        .into_iter()
        .filter_map(|row| {
            let role = row.name.clone()?;
            let worktree = row
                .worktree
                .clone()
                .or_else(|| repo::main_clone(&row.dir));
            Some(Project {
                dir: row.dir.clone(),
                role,
                worktree,
                row,
            })
        })
        .collect();
    list.sort_by(|a, b| a.dir.cmp(&b.dir));
    Ok(list)
}

pub fn projects_json() -> Result<String, String> {
    let list: Vec<Value> = projects()?
        .iter()
        .map(|p| {
            let keys = p.row.claude_keys.clone().unwrap_or(json!([]));
            let mcp = p.row.claude_mcp.clone();
            json!({
                "dir": short(&p.dir),
                "name": p.dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                "exists": p.dir.is_dir(),
                "role": p.role,
                "claudeKeys": keys,
                "mcp": mcp,
                "codex": p.row.codex_file,
                "picked": picked_mode(&p.dir),
                "worktree": p.worktree.as_deref().map(short),
            })
        })
        .collect();
    Ok(json!({ "projects": list, "roles": whystack_stack::roles::mode_names(&whystack_stack::find_stack::stack()?)? }).to_string())
}

pub fn picked_mode(dir: &Path) -> String {
    let Ok(text) = fs::read_to_string(dir.join(".whystack/config.toml")) else {
        return String::new();
    };
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            break;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let key = ['"', '\'']
            .iter()
            .find_map(|q| key.strip_prefix(*q).and_then(|k| k.strip_suffix(*q)))
            .unwrap_or(key);
        if key == "mode" {
            let value = value.trim();
            return match value.chars().next() {
                Some(q @ ('"' | '\'')) => value[1..].split(q).next().unwrap_or("").to_string(),
                _ => value.split('#').next().unwrap_or("").trim().to_string(),
            };
        }
    }
    String::new()
}

pub fn project_dir(dir: &str) -> Result<PathBuf, String> {
    let project = projects()?
        .into_iter()
        .find(|p| short(&p.dir) == dir)
        .ok_or_else(|| format!("whystack does not know the project {dir}"))?;
    if !project.dir.is_dir() {
        return Err(format!("{dir} is not on this computer any more"));
    }
    Ok(project.dir)
}

#[cfg(test)]
mod tests {
    use super::picked_mode;
    use std::fs;

    #[test]
    fn picked_mode_reads_the_top_level_key() {
        let dir = std::env::temp_dir().join(format!("whystack-picked-mode-{}", std::process::id()));
        fs::create_dir_all(dir.join(".whystack")).unwrap();
        let file = dir.join(".whystack/config.toml");
        for (text, want) in [
            ("mode = \"design\" # mine\n", "design"),
            ("mode = 'design'\n", "design"),
            ("\"mode\" = \"design\"\n", "design"),
            ("'mode' = 'design'\n", "design"),
            ("modes = \"x\"\n", ""),
            ("# a note\n[codex]\nmode = \"weird\"\n", ""),
            ("mode = none # bare\n", "none"),
        ] {
            fs::write(&file, text).unwrap();
            assert_eq!(picked_mode(&dir), want, "{text}");
        }
        fs::remove_dir_all(&dir).unwrap();
    }
}
