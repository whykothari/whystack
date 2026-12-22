use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const KEEP: Duration = Duration::from_secs(600);

const NO_DATE: [&str; 3] = [".git", "node_modules", "target"];

static READ: LazyLock<Mutex<HashMap<PathBuf, (Instant, Value)>>> = LazyLock::new(Mutex::default);

fn seconds(time: SystemTime) -> Option<u64> {
    time.duration_since(UNIX_EPOCH).ok().map(|d| d.as_secs())
}

fn read(dir: &Path) -> Result<Value, String> {
    let fail = |e: std::io::Error| format!("cannot read the folder: {e}");
    let top = fs::metadata(dir).map_err(fail)?;
    fs::read_dir(dir).map_err(fail)?;
    let (mut size, mut updated, mut linked) = (0, None, HashSet::new());
    let mut left = vec![(dir.to_path_buf(), true)];
    while let Some((folder, dated)) = left.pop() {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            let name = entry.file_name();
            if meta.is_dir() {
                if meta.dev() == top.dev() {
                    left.push((entry.path(), dated && !NO_DATE.iter().any(|skip| name == *skip)));
                }
                continue;
            }
            if meta.nlink() == 1 || linked.insert(meta.ino()) {
                size += meta.blocks() * 512;
            }
            if dated && name != ".DS_Store" {
                updated = updated.max(meta.modified().ok().and_then(seconds));
            }
        }
    }
    let created = top.created().ok().and_then(seconds);
    Ok(json!({"size": size, "created": created, "updated": updated.or_else(|| top.modified().ok().and_then(seconds))}))
}

pub fn facts_json(dir: &str) -> Result<String, String> {
    let dir = crate::workspace::allowed(dir)?;
    let kept = || READ.lock().unwrap_or_else(|p| p.into_inner());
    if let Some((at, facts)) = kept().get(&dir)
        && at.elapsed() < KEEP
    {
        return Ok(facts.to_string());
    }
    let facts = read(&dir)?;
    kept().insert(dir, (Instant::now(), facts.clone()));
    Ok(facts.to_string())
}

#[cfg(test)]
mod tests;
