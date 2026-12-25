use super::*;
use whystack_projects::files::{MAX_TEXT, looks_secret};

const MAX_FILES: usize = 200;

pub struct OwnSkill {
    pub name: String,
    pub folder: PathBuf,
    pub places: Vec<PathBuf>,
}

fn find(agents: &[&str], home: &Path, stack: Option<&Path>, path: &str) -> Result<(Value, PathBuf), String> {
    let row = agent_setup::skills(agents, home, stack)
        .rows
        .into_iter()
        .find(|row| row["path"] == path)
        .ok_or("the skill is not on this page, read the page again")?;
    let folder =
        home.join(path.trim_start_matches("~/")).canonicalize().map_err(|e| format!("cannot read {path}: {e}"))?;
    Ok((row, folder))
}

fn files_in(folder: &Path, at: &Path, out: &mut Vec<Value>) {
    let mut entries: Vec<_> = fs::read_dir(at).into_iter().flatten().flatten().collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Ok(kind) = entry.file_type() else { continue };
        if out.len() >= MAX_FILES || name.starts_with('.') || name == "node_modules" {
            continue;
        }
        let path = entry.path();
        if kind.is_dir() {
            files_in(folder, &path, out);
        } else if kind.is_file()
            && !looks_secret(&name)
            && let Ok(rel) = path.strip_prefix(folder)
        {
            let small = entry.metadata().is_ok_and(|meta| meta.len() <= MAX_TEXT);
            let text = small.then(|| fs::read_to_string(&path).ok()).flatten();
            let data = name.ends_with(".json") || name.ends_with(".toml");
            let text = if data { text.and_then(|t| Some(show_file::masked_text(&name, &t)?.0)) } else { text };
            out.push(json!({ "path": rel, "text": text }));
        }
    }
}

pub fn read(agents: &[&str], home: &Path, stack: Option<&Path>, path: &str) -> Result<Value, String> {
    let (mut row, folder) = find(agents, home, stack, path)?;
    let mut files = Vec::new();
    files_in(&folder, &folder, &mut files);
    row["files"] = json!(files);
    Ok(row)
}

pub fn own(agents: &[&str], home: &Path, stack: Option<&Path>, path: &str) -> Result<OwnSkill, String> {
    let (row, folder) = find(agents, home, stack, path)?;
    if row["source"] != "computer" {
        return Err(format!("{path} is not a skill of your own, so whystack does not remove it"));
    }
    let places = agent_setup::places_of(agents, home, &folder);
    Ok(OwnSkill { name: row["name"].as_str().unwrap_or_default().to_string(), folder, places })
}
