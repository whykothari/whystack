//! How often agents loaded each skill in the last 30 days, from the Claude and Codex session logs together.
//! It counts the same marks as `whystack stats`, and it reads the logs only on this computer.

use crate::setup::{home, root};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, SystemTime};

const DAYS: u64 = 30;

#[derive(Clone, Copy, PartialEq)]
enum Agent {
    Claude,
    Codex,
}

/// The names that one log file loads, with a count each.
type Loads = HashMap<String, u64>;

/// Each log file read so far: its size, its time, and its loads.
type Seen = HashMap<PathBuf, (u64, SystemTime, Loads)>;

/// The logs can hold many gigabytes. A file that has the same size and time as before keeps its old count.
static SEEN: Mutex<Option<Seen>> = Mutex::new(None);

/// Every .jsonl file under a folder that changed in the time window.
fn logs(
    dir: &Path,
    since: SystemTime,
    agent: Agent,
    out: &mut Vec<(PathBuf, Agent, u64, SystemTime)>,
) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        if meta.is_dir() {
            logs(&path, since, agent, out);
        } else if meta.is_file()
            && path.extension().is_some_and(|x| x == "jsonl")
            && modified >= since
        {
            out.push((path, agent, meta.len(), modified));
        }
    }
}

/// Each name that follows `start` and ends before `end`, such as the skill in "skill":"<name>".
fn names_between<'a>(text: &'a str, start: &str, end: char) -> impl Iterator<Item = &'a str> {
    text.match_indices(start).filter_map(move |(at, _)| {
        let rest = &text[at + start.len()..];
        let name = &rest[..rest.find(end)?];
        // A plugin skill is "plugin:name". The skill name is the last part.
        Some(name.rsplit(':').next().unwrap_or(name))
    })
}

/// Codex reads a skill as a file, so its logs name ".../skills/<name>/SKILL.md".
fn codex_names(text: &str) -> impl Iterator<Item = &str> {
    text.match_indices("/SKILL.md").filter_map(|(at, _)| {
        let before = &text[..at];
        let start = before.rfind("skills/")? + "skills/".len();
        let name = &before[start..];
        (!name.is_empty() && !name.contains('/')).then_some(name)
    })
}

fn count_file(path: &Path, agent: Agent) -> Loads {
    let mut loads = Loads::new();
    let Ok(bytes) = fs::read(path) else {
        return loads;
    };
    let text = String::from_utf8_lossy(&bytes);
    let mut add = |name: &str| *loads.entry(name.to_string()).or_default() += 1;
    match agent {
        Agent::Claude => {
            names_between(&text, "\"skill\":\"", '"').for_each(&mut add);
            names_between(&text, "<command-name>/", '<').for_each(&mut add);
        }
        Agent::Codex => codex_names(&text).for_each(&mut add),
    }
    loads
}

/// The loads of each file, read on all cores. Files with a count from before are not read again.
fn count_all(files: &[(PathBuf, Agent, u64, SystemTime)]) -> Vec<Loads> {
    let mut seen = SEEN.lock().unwrap_or_else(|p| p.into_inner());
    let seen = seen.get_or_insert_with(HashMap::new);
    let mut out: Vec<Option<Loads>> = files
        .iter()
        .map(|(path, _, size, time)| match seen.get(path) {
            Some((s, t, loads)) if s == size && t == time => Some(loads.clone()),
            _ => None,
        })
        .collect();
    let todo: Vec<usize> = (0..files.len()).filter(|i| out[*i].is_none()).collect();
    let workers = thread::available_parallelism().map_or(4, |n| n.get());
    let chunk = todo.len().div_ceil(workers).max(1);
    let counted: Vec<(usize, Loads)> = thread::scope(|scope| {
        let handles: Vec<_> = todo
            .chunks(chunk)
            .map(|part| {
                scope.spawn(move || {
                    part.iter()
                        .map(|&i| (i, count_file(&files[i].0, files[i].1)))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap_or_default())
            .collect()
    });
    for (i, loads) in counted {
        let (path, _, size, time) = &files[i];
        seen.insert(path.clone(), (*size, *time, loads.clone()));
        out[i] = Some(loads);
    }
    out.into_iter().map(Option::unwrap_or_default).collect()
}

pub fn usage_json() -> Result<String, String> {
    let root = root()?;
    let home = home().ok_or("cannot find your home folder")?;
    let mut skills: Vec<(String, String)> = Vec::new();
    // A tool folder is optional, because branches from before tools/ have none.
    let tools = fs::read_dir(root.join("tools"))
        .into_iter()
        .flatten()
        .flatten();
    for role in fs::read_dir(root.join("roles"))
        .map_err(|e| format!("cannot read roles: {e}"))?
        .flatten()
        .chain(tools)
    {
        let Ok(folders) = fs::read_dir(role.path().join("skills")) else {
            continue;
        };
        for folder in folders.flatten() {
            if folder.path().join("SKILL.md").is_file() {
                skills.push((
                    folder.file_name().to_string_lossy().into_owned(),
                    role.file_name().to_string_lossy().into_owned(),
                ));
            }
        }
    }

    let since = SystemTime::now() - Duration::from_secs(DAYS * 24 * 60 * 60);
    let mut files = Vec::new();
    logs(
        &home.join(".claude/projects"),
        since,
        Agent::Claude,
        &mut files,
    );
    logs(
        &home.join(".codex/sessions"),
        since,
        Agent::Codex,
        &mut files,
    );
    let mut totals: HashMap<&str, (u64, u64)> = skills
        .iter()
        .map(|(name, _)| (name.as_str(), (0, 0)))
        .collect();
    for (loads, (_, agent, _, _)) in count_all(&files).iter().zip(&files) {
        for (name, n) in loads {
            if let Some(total) = totals.get_mut(name.as_str()) {
                match agent {
                    Agent::Claude => total.0 += n,
                    Agent::Codex => total.1 += n,
                }
            }
        }
    }

    let mut rows: Vec<Value> = skills
        .iter()
        .map(|(name, role)| {
            let (claude, codex) = totals[name.as_str()];
            json!({ "name": name, "role": role, "claude": claude, "codex": codex, "total": claude + codex })
        })
        .collect();
    rows.sort_by(|a, b| {
        b["total"]
            .as_u64()
            .cmp(&a["total"].as_u64())
            .then(a["name"].as_str().cmp(&b["name"].as_str()))
    });
    let sessions = |agent| files.iter().filter(|f| f.1 == agent).count();
    Ok(json!({
        "days": DAYS,
        "sessions": { "claude": sessions(Agent::Claude), "codex": sessions(Agent::Codex) },
        "skills": rows,
    })
    .to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_skill_names() {
        let claude = r#"{"input":{"skill":"grilling"}} <command-name>/unslop</command-name> {"skill":"codex:rescue"}"#;
        let found: Vec<&str> = names_between(claude, "\"skill\":\"", '"')
            .chain(names_between(claude, "<command-name>/", '<'))
            .collect();
        assert_eq!(found, ["grilling", "rescue", "unslop"]);
        let codex = "cat /x/.agents/skills/bro/SKILL.md and skills/a/b/SKILL.md";
        assert_eq!(codex_names(codex).collect::<Vec<_>>(), ["bro"]);
    }
}
