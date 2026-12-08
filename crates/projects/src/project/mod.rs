mod find_top;
mod refuse_links;
mod sub_projects;

pub use find_top::*;
pub use refuse_links::*;
pub use sub_projects::*;

use whystack_stack::find_stack::short;
use std::fs;
use std::path::{Path, PathBuf};

pub struct Project {
    pub dir: PathBuf,
    pub role: String,
    pub worktree: Option<PathBuf>,
}

type ModeSource = fn() -> Result<Vec<Project>, String>;

static MODE_SOURCE: std::sync::OnceLock<ModeSource> = std::sync::OnceLock::new();

pub fn use_mode_source(source: ModeSource) {
    let _ = MODE_SOURCE.set(source);
}

pub fn mode_of(dir: &Path) -> Option<String> {
    projects()
        .ok()?
        .into_iter()
        .find(|p| p.dir == dir)
        .map(|p| p.role)
}

pub fn projects() -> Result<Vec<Project>, String> {
    MODE_SOURCE.get().map_or(Ok(Vec::new()), |source| source())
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
