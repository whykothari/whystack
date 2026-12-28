mod apply;
pub mod build;
mod rows;
pub mod secrets;
pub mod skills;
#[cfg(test)]
mod tests;

pub use apply::{apply, setup_json};

use crate::device::adapters::hooks::import::Edits;
use serde_json::{Value, json};
use std::fs;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use whystack_base::encryption::random_hex;
use whystack_providers::agents::connected_agents::known;
use whystack_stack::find_stack::{home, short};

const STALE: &str = "Your Mac changed after the preview, so nothing changed. Look at the new preview, then try again";

pub struct Want {
    pub home: PathBuf,
    pub agents: Vec<String>,
}

impl Want {
    pub fn new(agents: &[String]) -> Result<Want, String> {
        let home = home().and_then(|h| fs::canonicalize(h).ok()).ok_or("cannot find your home folder")?;
        if let Some(id) = agents.iter().find(|id| !known(id)) {
            return Err(format!("unknown agent {id}"));
        }
        let mut agents = agents.to_vec();
        agents.sort();
        agents.dedup();
        if agents.is_empty() { Err("pick at least one agent".into()) } else { Ok(Want { home, agents }) }
    }

    fn from_body(value: &Value) -> Result<Want, String> {
        let ids = value["agents"].as_array().ok_or("agents is missing")?;
        Want::new(&ids.iter().filter_map(|v| v.as_str().map(str::to_string)).collect::<Vec<_>>())
    }
}

pub struct Left {
    pub name: String,
    pub kind: &'static str,
    pub why: String,
}

impl Left {
    pub fn new(name: &str, kind: &'static str, why: &str) -> Left {
        Left { name: name.into(), kind, why: why.into() }
    }
}

pub struct Move {
    pub from: PathBuf,
    pub skill: String,
    pub relink: bool,
    pub keep: bool,
}

#[derive(Default)]
pub struct Items(Vec<(&'static str, String, Vec<String>, Option<String>)>);

impl Items {
    pub fn add(&mut self, kind: &'static str, name: &str, from: &str, renamed: Option<&str>) {
        match self.0.iter_mut().find(|(k, n, ..)| *k == kind && n == name) {
            Some((_, _, places, _)) => places.push(from.into()),
            None => self.0.push((kind, name.into(), vec![from.into()], renamed.map(str::to_string))),
        }
    }

    fn list(&self, kind: &str) -> Vec<Value> {
        let rows = self.0.iter().filter(|(k, ..)| *k == kind);
        rows.map(|(_, name, from, renamed)| {
            let mut row = json!({ "name": name, "from": from });
            if let Some(old) = renamed {
                row["renamedFrom"] = json!(old);
            }
            row
        })
        .collect()
    }
}

#[derive(Default)]
pub struct Built {
    pub stack: PathBuf,
    pub items: Items,
    pub left: Vec<Left>,
    pub trust: Vec<String>,
    pub moves: Vec<Move>,
    pub rules: Vec<PathBuf>,
    pub edits: Edits,
    pub shown: Vec<String>,
    pub rows: Vec<Value>,
    pub sum: String,
}

impl Built {
    pub fn row(&mut self, path: &Path, change: &str, to: &str) {
        let to = format!("~/.whystack/stack/{to}");
        self.rows.push(json!({ "path": short(path), "change": change, "to": to, "diff": "" }));
    }

    pub fn json(&self) -> Value {
        let items = |kind| self.items.list(kind);
        let left = self.left.iter().map(|l| json!({ "name": l.name, "kind": l.kind, "why": l.why }));
        json!({
            "items": { "skills": items("skills"), "plugins": items("plugins"), "hooks": items("hooks"), "servers": items("servers") },
            "files": self.rows,
            "left": left.collect::<Vec<_>>(),
            "trust": self.trust,
            "sum": self.sum,
        })
    }
}

struct Room(PathBuf);

impl Room {
    fn new(parent: &Path) -> Result<Room, String> {
        let parent = fs::canonicalize(parent).map_err(|e| format!("cannot read {}: {e}", parent.display()))?;
        let dir = parent.join(format!(".whystack-import.{}", random_hex(8)?));
        fs::DirBuilder::new().mode(0o700).create(&dir).map_err(|e| format!("cannot make {}: {e}", dir.display()))?;
        Ok(Room(dir))
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn preview(want: &Want) -> Result<Value, String> {
    let room = Room::new(&std::env::temp_dir())?;
    Ok(build::build(&room.0, want)?.json())
}

pub fn preview_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    if value["kind"] != "mac" {
        return Err("only the setup from this Mac has a preview".into());
    }
    preview(&Want::from_body(&value)?).map(|v| v.to_string())
}
