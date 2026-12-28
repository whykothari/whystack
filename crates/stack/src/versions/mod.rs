mod files;
mod numbers;
#[cfg(test)]
mod tests;

pub use files::Files;
pub use numbers::{Level, bump};

use crate::Stack;
use crate::plugins::{MANIFESTS, plugin_folder};
use crate::registry::{HOOKS, PLUGINS, SKILLS, lock, mode_listed};
use crate::stack_files::names_in;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

#[derive(Clone, Debug, PartialEq)]
pub struct Saved {
    pub version: String,
    pub commit: String,
    pub files: Files,
}

pub type Baseline = BTreeMap<String, Saved>;

struct Item {
    key: String,
    kind: &'static str,
    name: String,
    numbered: bool,
    saved: Saved,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub key: String,
    pub kind: &'static str,
    pub name: String,
    pub from: String,
    pub to: String,
    pub level: Level,
    pub became_yours: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Yours {
    pub row: String,
    pub name: String,
    pub shop: String,
}

impl Change {
    pub fn to_json(&self) -> Value {
        json!({ "kind": self.kind, "name": self.name, "from": self.from, "to": self.to,
            "level": self.level.name(), "becameYours": self.became_yours })
    }
}

pub struct Compared {
    pub changes: Vec<Change>,
    pub yours: Vec<Yours>,
    waiting: BTreeSet<String>,
    items: Vec<Item>,
    old: Baseline,
}

fn row_of(rows: &lock::Rows, key: &str) -> Option<String> {
    let role =
        key.strip_prefix("roles/").and_then(|rest| rest.split_once('/')).map(|(role, _)| format!("roles/{role}"));
    std::iter::once(key.to_string()).chain(role).find(|k| rows.contains_key(k))
}

fn version_in(dir: &Path, kind: &str) -> Option<String> {
    if kind == "skill" {
        return numbers::skill_version(&fs::read_to_string(dir.join("SKILL.md")).ok()?);
    }
    MANIFESTS.iter().find_map(|file| numbers::manifest_version(&fs::read_to_string(dir.join(file)).ok()?))
}

fn items(stack: &Stack, rows: &lock::Rows) -> Vec<Item> {
    let mut found = Vec::new();
    for (top, kind) in [(SKILLS, "skill"), (PLUGINS, "plugin"), (HOOKS, "hook"), ("mods", "mod")] {
        found.extend(names_in(&stack.root.join(top)).into_iter().map(|name| (format!("{top}/{name}"), kind, name)));
    }
    for role in stack.roles() {
        let dir = stack.root.join("roles").join(&role);
        for name in names_in(&dir).into_iter().filter(|n| dir.join(n).join(format!("{n}.toml")).is_file()) {
            found.push((format!("roles/{role}/{name}"), "role", name));
        }
    }
    found
        .into_iter()
        .filter(|(key, ..)| fs::symlink_metadata(stack.root.join(key)).is_ok_and(|m| m.is_dir()))
        .map(|(key, kind, name)| {
            let dir = stack.root.join(&key);
            let version = version_in(&dir, kind);
            let commit = row_of(rows, &key).map(|row| rows[&row].commit.clone()).unwrap_or_default();
            let saved =
                Saved { version: version.clone().unwrap_or_default(), commit, files: files::read(&dir, kind, &name) };
            Item { key, kind, name, numbered: version.is_some(), saved }
        })
        .collect()
}

fn parts(stack: &Stack, mode: &str) -> Vec<String> {
    let Some(config) = stack.config_of(mode) else {
        return Vec::new();
    };
    let mut out: Vec<String> = mode_listed(&config, "skills").iter().map(|n| format!("{SKILLS}/{n}")).collect();
    for name in mode_listed(&config, "inherit") {
        match stack.config_of(&name) {
            Some(file) => out.push(format!("roles/{}/{name}", Stack::role_of(&file))),
            None => out.extend(plugin_folder(&stack.root, &name).map(|top| format!("{top}/{name}"))),
        }
    }
    out
}

pub fn mode_items(stack: &Stack, mode: &str) -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    let mut todo: Vec<String> =
        stack.config_of(mode).map(|file| format!("roles/{}/{mode}", Stack::role_of(&file))).into_iter().collect();
    while let Some(key) = todo.pop() {
        if !seen.insert(key.clone()) {
            continue;
        }
        if key.starts_with("roles/")
            && let Some(name) = key.rsplit('/').next()
        {
            todo.extend(parts(stack, name));
        }
    }
    seen
}

pub fn compare(stack: &Stack, old: Baseline) -> Compared {
    let rows = lock::read(&stack.root).unwrap_or_default();
    let items = items(stack, &rows);
    let mut levels: BTreeMap<String, Level> = BTreeMap::new();
    let mut edited = BTreeSet::new();
    for item in &items {
        let Some(was) = old.get(&item.key) else { continue };
        if was.version != item.saved.version || was.commit != item.saved.commit {
            continue;
        }
        if let Some(level) = files::level(&was.files, &item.saved.files) {
            levels.insert(item.key.clone(), level);
            edited.insert(item.key.clone());
        }
    }
    let modes: Vec<(&str, Vec<String>)> = items
        .iter()
        .filter(|i| i.kind == "role" && old.contains_key(&i.key))
        .map(|i| (i.key.as_str(), parts(stack, &i.name)))
        .collect();
    loop {
        let mut moved = false;
        for (key, parts) in &modes {
            let top = parts.iter().filter_map(|part| levels.get(part).copied()).max();
            if top > levels.get(*key).copied() {
                levels.extend(top.map(|level| (key.to_string(), level)));
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    let edited_rows: BTreeSet<String> = edited.iter().filter_map(|key| row_of(&rows, key)).collect();
    let yours = edited_rows
        .iter()
        .map(|row| Yours {
            row: row.clone(),
            name: row.rsplit('/').next().unwrap_or_default().to_string(),
            shop: rows[row].shop.clone(),
        })
        .collect();
    let row_edited = |key: &str| row_of(&rows, key).map(|row| edited_rows.contains(&row));
    let changes = items
        .iter()
        .filter(|item| item.numbered && row_edited(&item.key) != Some(false))
        .filter_map(|item| {
            let level = *levels.get(&item.key)?;
            Some(Change {
                key: item.key.clone(),
                kind: item.kind,
                name: item.name.clone(),
                from: item.saved.version.clone(),
                to: bump(&item.saved.version, level),
                level,
                became_yours: row_edited(&item.key).is_some(),
            })
        })
        .collect();
    Compared { changes, yours, waiting: levels.into_keys().collect(), items, old }
}

impl Compared {
    pub fn is_empty(&self) -> bool {
        self.changes.is_empty() && self.yours.is_empty()
    }

    pub fn settled(&self) -> Baseline {
        let to: BTreeMap<&str, &str> = self.changes.iter().map(|c| (c.key.as_str(), c.to.as_str())).collect();
        let gone = |key: &str| self.yours.iter().any(|y| key == y.row || key.starts_with(&format!("{}/", y.row)));
        self.items
            .iter()
            .map(|item| {
                let mut saved = item.saved.clone();
                if let Some(version) = to.get(item.key.as_str()) {
                    saved.version = version.to_string();
                }
                if gone(&item.key) {
                    saved.commit.clear();
                }
                (item.key.clone(), saved)
            })
            .collect()
    }

    pub fn recorded(&self) -> Baseline {
        self.items
            .iter()
            .map(|item| {
                let kept = self.old.get(&item.key).filter(|_| self.waiting.contains(&item.key));
                (item.key.clone(), kept.unwrap_or(&item.saved).clone())
            })
            .collect()
    }

    pub fn rows_left(&self, stack: &Stack) -> Result<Option<lock::Rows>, String> {
        if self.yours.is_empty() {
            return Ok(None);
        }
        let mut rows = lock::read(&stack.root)?;
        for item in &self.yours {
            rows.remove(&item.row);
        }
        Ok(Some(rows))
    }
}

pub fn new_texts(stack: &Stack, change: &Change) -> Result<Vec<(String, String)>, String> {
    let files: &[&str] = if change.kind == "skill" { &["SKILL.md"] } else { &MANIFESTS };
    let mut out = Vec::new();
    for file in files {
        let path = format!("{}/{file}", change.key);
        let full = stack.root.join(&path);
        if !full.is_file() {
            continue;
        }
        let text = fs::read_to_string(&full).map_err(|e| format!("cannot read {path}: {e}"))?;
        let new = if change.kind == "skill" {
            numbers::skill_with_version(&text, &change.to)
        } else {
            numbers::manifest_with_version(&text, &change.to)
        };
        out.extend(new.map(|new| (path, new)));
    }
    Ok(out)
}

pub fn to_json(baseline: &Baseline) -> Value {
    let items: Map<String, Value> = baseline
        .iter()
        .map(|(key, s)| (key.clone(), json!({ "version": s.version, "commit": s.commit, "files": s.files })))
        .collect();
    Value::Object(items)
}

pub fn from_json(value: &Value) -> Baseline {
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    value
        .as_object()
        .into_iter()
        .flatten()
        .map(|(key, v)| {
            let files = v["files"].as_object().into_iter().flatten().map(|(p, sum)| (p.clone(), text(sum))).collect();
            (key.clone(), Saved { version: text(&v["version"]), commit: text(&v["commit"]), files })
        })
        .collect()
}
