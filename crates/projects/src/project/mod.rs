mod find_top;
pub mod folder_facts;
pub mod languages;
mod refuse_links;
mod sub_projects;

pub use find_top::*;
pub use refuse_links::*;
pub use sub_projects::*;

use std::path::{Path, PathBuf};
use whystack_stack::find_stack::short;
use whystack_stack::stack_files::toml_json;

pub struct Project {
    pub dir: PathBuf,
    pub worktree: Option<PathBuf>,
}

type ModeSource = fn() -> Result<Vec<Project>, String>;

static MODE_SOURCE: std::sync::OnceLock<ModeSource> = std::sync::OnceLock::new();

pub fn use_mode_source(source: ModeSource) {
    let _ = MODE_SOURCE.set(source);
}

pub fn projects() -> Result<Vec<Project>, String> {
    MODE_SOURCE.get().map_or(Ok(Vec::new()), |source| source())
}

pub fn picked_mode(dir: &Path) -> String {
    let config = toml_json(&dir.join(".whystack/config.toml")).unwrap_or_default();
    config["mode"].as_str().unwrap_or_default().to_string()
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
            ("mode = none # bare\n", ""),
        ] {
            fs::write(&file, text).unwrap();
            assert_eq!(picked_mode(&dir), want, "{text}");
        }
        fs::remove_dir_all(&dir).unwrap();
    }
}
