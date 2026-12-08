use whystack_base::{database, encryption};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProjectMode {
    pub dir: PathBuf,
    pub name: Option<String>,
    pub worktree: Option<PathBuf>,
    pub id: Option<String>,
    pub approved: Option<String>,
    pub agents: Map<String, Value>,
}

fn text(value: &Value) -> Option<String> {
    value.as_str().map(str::to_string)
}

impl ProjectMode {
    pub fn new(dir: &Path) -> ProjectMode {
        ProjectMode {
            dir: dir.to_path_buf(),
            ..ProjectMode::default()
        }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "dir": self.dir.display().to_string(), "name": self.name,
            "worktree": self.worktree.as_ref().map(|w| w.display().to_string()),
            "id": self.id, "approved": self.approved, "agents": self.agents,
        })
    }

    pub fn from_json(v: &Value) -> ProjectMode {
        ProjectMode {
            dir: PathBuf::from(v["dir"].as_str().unwrap_or_default()),
            name: text(&v["name"]),
            worktree: text(&v["worktree"]).map(PathBuf::from),
            id: text(&v["id"]),
            approved: text(&v["approved"]),
            agents: v["agents"].as_object().cloned().unwrap_or_default(),
        }
    }

    pub fn agent(&self, id: &str) -> &Value {
        self.agents.get(id).unwrap_or(&Value::Null)
    }

    pub fn old(&self, id: &str) -> Option<&Value> {
        Some(&self.agent(id)["old"]).filter(|v| !v.is_null())
    }

    pub fn list(&self, id: &str, key: &str) -> Vec<String> {
        whystack_stack::stack_files::strings(&self.agent(id)[key])
    }

    pub fn flag(&self, id: &str, key: &str) -> bool {
        self.agent(id)[key] == Value::Bool(true)
    }

    pub fn set(&mut self, id: &str, key: &str, value: impl Into<Value>) {
        let agent = self.agents.entry(id).or_insert_with(|| json!({}));
        if let Some(map) = agent.as_object_mut() {
            map.insert(key.to_string(), value.into());
        }
    }

    pub fn push(&mut self, id: &str, key: &str, item: String) {
        let mut list = self.list(id, key);
        list.push(item);
        self.set(id, key, list);
    }

    fn olds(&self) -> Vec<&Value> {
        self.agents.values().map(|a| &a["old"]).filter(|v| !v.is_null()).collect()
    }

    fn olds_mut(&mut self) -> Vec<&mut Value> {
        self.agents
            .values_mut()
            .filter_map(|a| a.get_mut("old"))
            .filter(|v| !v.is_null())
            .collect()
    }

    pub fn has_mode(&self) -> bool {
        self.name.is_some()
    }

    pub fn seal(&self, key: Option<&[u8; 32]>) -> Result<ProjectMode, String> {
        let mut out = self.clone();
        let Some(key) = key else {
            return Ok(out);
        };
        for field in out.olds_mut() {
            for entry in field.as_array_mut().into_iter().flatten() {
                let had = entry["had"] == Value::Bool(true);
                let wrote = entry.get("wrote").is_some();
                for (name, keep) in [("value", had), ("wrote", wrote)] {
                    if keep && !encryption::is_sealed(&entry[name]) {
                        entry[name] = encryption::seal_value(key, &entry[name])?;
                    }
                }
            }
        }
        Ok(out)
    }

    pub fn sealed(&self) -> bool {
        self.olds().into_iter().any(|f| {
            encryption::is_sealed(f) || f.as_array().into_iter().flatten().any(|e| encryption::is_sealed(&e["value"]) || encryption::is_sealed(&e["wrote"]))
        })
    }

    pub fn plain_old(&self) -> bool {
        self.olds()
            .into_iter()
            .flat_map(|f| f.as_array().into_iter().flatten())
            .any(|e| e["had"] == Value::Bool(true) && !encryption::is_sealed(&e["value"]))
    }

    pub fn open(&self, key: impl FnOnce() -> Option<[u8; 32]>) -> Result<ProjectMode, String> {
        let mut out = self.clone();
        if !self.sealed() {
            return Ok(out);
        }
        let shown = whystack_stack::find_stack::short(&self.dir);
        let key = key().ok_or_else(|| format!("cannot read the old settings of {shown}: the vault key is not available. Nothing changed"))?;
        let plain = |v: &Value| encryption::open_value(&key, v);
        for field in out.olds_mut() {
            if encryption::is_sealed(field) {
                *field = plain(field).unwrap_or(Value::Null);
            }
            for entry in field.as_array_mut().into_iter().flatten() {
                if encryption::is_sealed(&entry["value"]) {
                    match plain(&entry["value"]) {
                        Some(v) => entry["value"] = v,
                        None => {
                            entry["had"] = Value::Bool(false);
                            entry["value"] = Value::Null;
                        }
                    }
                }
                if encryption::is_sealed(&entry["wrote"]) {
                    match plain(&entry["wrote"]) {
                        Some(v) => entry["wrote"] = v,
                        None => {
                            if let Some(m) = entry.as_object_mut() {
                                m.shift_remove("wrote");
                            }
                        }
                    }
                }
            }
        }
        Ok(out)
    }

    pub fn secret_old(&self) -> Option<String> {
        self.olds()
            .into_iter()
            .filter_map(Value::as_array)
            .flatten()
            .filter(|e| e["had"] == Value::Bool(true) && !encryption::is_sealed(&e["value"]))
            .find_map(|e| {
                let path: Vec<&str> = e["path"].as_array()?.iter().filter_map(Value::as_str).collect();
                let inner = secret_in(&e["value"]);
                (path.iter().any(|p| secret_word(p)) || inner.is_some())
                    .then(|| path.iter().map(|p| p.to_string()).chain(inner).collect::<Vec<_>>().join("."))
            })
    }
}

fn secret_word(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    ["token", "secret", "password", "passwd", "auth", "credential", "cookie", "api_key", "apikey", "private_key"]
        .iter()
        .any(|w| name.contains(w))
        || name.ends_with("key")
}

fn secret_in(value: &Value) -> Option<String> {
    match value {
        Value::Object(map) => map.iter().find_map(|(k, v)| {
            if secret_word(k) {
                Some(k.clone())
            } else {
                secret_in(v).map(|inner| format!("{k}.{inner}"))
            }
        }),
        _ => None,
    }
}

pub fn key(dir: &Path) -> String {
    dir.display().to_string()
}

pub fn load(db: &Connection, dir: &Path) -> Result<Option<ProjectMode>, String> {
    let found: Option<String> = db
        .query_row(
            "SELECT json(data) FROM project_modes WHERE dir = ?1",
            params![key(dir)],
            |r| r.get(0),
        )
        .optional()
        .map_err(database::err)?;
    Ok(found
        .and_then(|t| serde_json::from_str(&t).ok())
        .map(|v| ProjectMode::from_json(&v)))
}

pub fn save(db: &Connection, owned: &ProjectMode, vault_key: Option<&[u8; 32]>) -> Result<(), String> {
    let stored = owned.seal(vault_key)?;
    db.execute(
        "INSERT INTO project_modes (dir, data) VALUES (?1, jsonb(?2))
         ON CONFLICT (dir) DO UPDATE SET data = excluded.data",
        params![key(&owned.dir), stored.to_json().to_string()],
    )
    .map_err(database::err)?;
    Ok(())
}

pub fn remove(db: &Connection, dir: &Path) -> Result<(), String> {
    db.execute("DELETE FROM project_modes WHERE dir = ?1", params![key(dir)])
        .map_err(database::err)?;
    Ok(())
}

pub fn all(db: &Connection) -> Result<Vec<ProjectMode>, String> {
    let mut query = db
        .prepare("SELECT json(data) FROM project_modes ORDER BY dir")
        .map_err(database::err)?;
    let rows = query
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(database::err)?;
    Ok(rows
        .flatten()
        .filter_map(|t| serde_json::from_str::<Value>(&t).ok())
        .map(|v| ProjectMode::from_json(&v))
        .collect())
}

pub fn applied_in(state: &Path, start: &Path, stop: &Path) -> Option<(PathBuf, String)> {
    let file = state.join(database::FILE);
    let db = Connection::open_with_flags(&file, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    let mut dir = Some(start);
    while let Some(d) = dir.filter(|d| *d != Path::new("/") && *d != stop) {
        let name = load(&db, d).ok().flatten().and_then(|row| row.name);
        if let Some(name) = name {
            return Some((d.to_path_buf(), name));
        }
        if d.join(".whystack/config.toml").is_file() || d.join(".git").exists() {
            return None;
        }
        dir = d.parent();
    }
    None
}

pub fn applied(start: &Path) -> Option<(PathBuf, String)> {
    let start = std::fs::canonicalize(start).ok()?;
    let stop = whystack_stack::find_stack::home().and_then(|h| std::fs::canonicalize(h).ok())?;
    applied_in(&whystack_base::whystack_folders::state_dir().ok()?, &start, &stop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_a_row_per_project() {
        let dir = std::env::temp_dir().join(format!("whystack-owned-{}", std::process::id()));
        let db = database::open_in(&dir).unwrap();
        let mut row = ProjectMode::new(Path::new("/p"));
        row.name = Some("engineering".into());
        row.set("claude", "mcp", vec!["a"]);
        row.set("claude", "old", json!([{ "path": ["x"], "had": false, "value": null }, { "path": ["y"], "had": true, "value": "tok" }]));
        let k = [3u8; 32];
        save(&db, &row, Some(&k)).unwrap();
        let back = load(&db, Path::new("/p")).unwrap().unwrap();
        assert!(back.sealed() && !back.plain_old());
        assert_eq!(back.old("claude").unwrap()[0]["path"], json!(["x"]));
        assert!(back.open(|| None).is_err());
        assert_eq!(back.open(|| Some(k)).unwrap(), row);
        save(&db, &back, Some(&k)).unwrap();
        assert_eq!(load(&db, Path::new("/p")).unwrap().unwrap().open(|| Some(k)).unwrap(), row);
        assert_eq!(all(&db).unwrap().len(), 1);
        remove(&db, Path::new("/p")).unwrap();
        assert_eq!(load(&db, Path::new("/p")).unwrap(), None);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn finds_the_applied_mode_above_a_folder() {
        let dir = std::env::temp_dir().join(format!("whystack-applied-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let top = dir.join("home/p");
        std::fs::create_dir_all(top.join("a/b")).unwrap();
        let state = dir.join("state");
        let db = database::open_in(&state).unwrap();
        let mut row = ProjectMode::new(&top);
        row.name = Some("design".into());
        save(&db, &row, None).unwrap();
        let stop = dir.join("home");
        assert_eq!(applied_in(&state, &top.join("a/b"), &stop), Some((top.clone(), "design".into())));
        std::fs::create_dir_all(top.join("a/.git")).unwrap();
        assert_eq!(applied_in(&state, &top.join("a/b"), &stop), None);
        assert_eq!(applied_in(&dir.join("none"), &top, &stop), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
