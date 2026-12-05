use whystack_base::{database, encryption};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Owned {
    pub dir: PathBuf,
    pub name: Option<String>,
    pub worktree: Option<PathBuf>,
    pub id: Option<String>,
    pub approved: Option<String>,
    pub claude_old: Option<Value>,
    pub codex_old: Option<Value>,
    pub cursor_old: Option<Value>,
    pub copilot_old: Option<Value>,
    pub antigravity_old: Option<Value>,
    pub claude_keys: Option<Value>,
    pub claude_mcp: Vec<String>,
    pub claude_off: Vec<String>,
    pub copilot_off: Vec<String>,
    pub cursor_off: Vec<String>,
    pub codex_trust: bool,
    pub codex_file: bool,
    pub codex_declined: bool,
}

fn list(value: &Value) -> Vec<String> {
    whystack_stack::stack_files::strings(value)
}

fn text(value: &Value) -> Option<String> {
    value.as_str().map(str::to_string)
}

fn some(value: &Value) -> Option<Value> {
    (!value.is_null()).then(|| value.clone())
}

impl Owned {
    pub fn new(dir: &Path) -> Owned {
        Owned {
            dir: dir.to_path_buf(),
            ..Owned::default()
        }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "dir": self.dir.display().to_string(), "name": self.name,
            "worktree": self.worktree.as_ref().map(|w| w.display().to_string()),
            "id": self.id, "approved": self.approved, "claude_old": self.claude_old,
            "codex_old": self.codex_old, "claude_keys": self.claude_keys,
            "claude_mcp": self.claude_mcp, "claude_off": self.claude_off,
            "copilot_off": self.copilot_off, "cursor_off": self.cursor_off,
            "codex_trust": self.codex_trust, "codex_file": self.codex_file,
            "codex_declined": self.codex_declined, "cursor_old": self.cursor_old,
            "copilot_old": self.copilot_old, "antigravity_old": self.antigravity_old,
        })
    }

    pub fn from_json(v: &Value) -> Owned {
        Owned {
            dir: PathBuf::from(v["dir"].as_str().unwrap_or_default()),
            name: text(&v["name"]),
            worktree: text(&v["worktree"]).map(PathBuf::from),
            id: text(&v["id"]),
            approved: text(&v["approved"]),
            claude_old: some(&v["claude_old"]),
            codex_old: some(&v["codex_old"]),
            cursor_old: some(&v["cursor_old"]),
            copilot_old: some(&v["copilot_old"]),
            antigravity_old: some(&v["antigravity_old"]),
            claude_keys: some(&v["claude_keys"]),
            claude_mcp: list(&v["claude_mcp"]),
            claude_off: list(&v["claude_off"]),
            copilot_off: list(&v["copilot_off"]),
            cursor_off: list(&v["cursor_off"]),
            codex_trust: v["codex_trust"] == Value::Bool(true),
            codex_file: v["codex_file"] == Value::Bool(true),
            codex_declined: v["codex_declined"] == Value::Bool(true),
        }
    }

    fn olds(&self) -> [&Option<Value>; 5] {
        [&self.claude_old, &self.codex_old, &self.cursor_old, &self.copilot_old, &self.antigravity_old]
    }

    fn olds_mut(&mut self) -> [&mut Option<Value>; 5] {
        [&mut self.claude_old, &mut self.codex_old, &mut self.cursor_old, &mut self.copilot_old, &mut self.antigravity_old]
    }

    pub fn has_mode(&self) -> bool {
        self.name.is_some()
    }

    pub fn seal(&self, key: Option<&[u8; 32]>) -> Result<Owned, String> {
        let mut out = self.clone();
        let Some(key) = key else {
            return Ok(out);
        };
        for field in out.olds_mut() {
            for entry in field.iter_mut().filter_map(Value::as_array_mut).flatten() {
                let had = entry["had"] == Value::Bool(true);
                let wrote = entry.get("wrote").is_some();
                for (name, keep) in [("value", had), ("wrote", wrote)] {
                    if keep && !is_sealed(&entry[name]) {
                        let (nonce, data) = encryption::seal(key, entry[name].to_string().as_bytes())?;
                        entry[name] = json!({ "sealed": [hex(&nonce), hex(&data)] });
                    }
                }
            }
        }
        Ok(out)
    }

    pub fn sealed(&self) -> bool {
        self.olds().into_iter().flatten().any(|f| {
            is_sealed(f) || f.as_array().into_iter().flatten().any(|e| is_sealed(&e["value"]) || is_sealed(&e["wrote"]))
        })
    }

    pub fn plain_old(&self) -> bool {
        self.olds()
            .into_iter()
            .flatten()
            .flat_map(|f| f.as_array().into_iter().flatten())
            .any(|e| e["had"] == Value::Bool(true) && !is_sealed(&e["value"]))
    }

    pub fn open(&self, key: impl FnOnce() -> Option<[u8; 32]>) -> Result<Owned, String> {
        let mut out = self.clone();
        if !self.sealed() {
            return Ok(out);
        }
        let shown = whystack_stack::find_stack::short(&self.dir);
        let key = key().ok_or_else(|| format!("cannot read the old settings of {shown}: the vault key is not available. Nothing changed"))?;
        let plain = |v: &Value| -> Option<Value> {
            let part = |i: usize| v["sealed"][i].as_str().and_then(unhex).unwrap_or_default();
            encryption::open(&key, &part(0), &part(1)).ok().and_then(|p| serde_json::from_slice(&p).ok())
        };
        for field in out.olds_mut() {
            if let Some(v) = field.as_ref().filter(|v| is_sealed(v)) {
                *field = plain(v);
            }
            for entry in field.iter_mut().filter_map(Value::as_array_mut).flatten() {
                if is_sealed(&entry["value"]) {
                    match plain(&entry["value"]) {
                        Some(v) => entry["value"] = v,
                        None => {
                            entry["had"] = Value::Bool(false);
                            entry["value"] = Value::Null;
                        }
                    }
                }
                if is_sealed(&entry["wrote"]) {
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
            .flatten()
            .filter_map(Value::as_array)
            .flatten()
            .filter(|e| e["had"] == Value::Bool(true) && !is_sealed(&e["value"]))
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

fn is_sealed(v: &Value) -> bool {
    v.as_object().is_some_and(|m| m.len() == 1 && m.get("sealed").is_some_and(Value::is_array))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect()
}

pub fn key(dir: &Path) -> String {
    dir.display().to_string()
}

pub fn load(db: &Connection, dir: &Path) -> Result<Option<Owned>, String> {
    let found: Option<String> = db
        .query_row(
            "SELECT data FROM projects WHERE dir = ?1",
            params![key(dir)],
            |r| r.get(0),
        )
        .optional()
        .map_err(database::err)?;
    Ok(found
        .and_then(|t| serde_json::from_str(&t).ok())
        .map(|v| Owned::from_json(&v)))
}

pub fn save(db: &Connection, owned: &Owned, vault_key: Option<&[u8; 32]>) -> Result<(), String> {
    let stored = owned.seal(vault_key)?;
    db.execute(
        "INSERT INTO projects (dir, data) VALUES (?1, ?2)
         ON CONFLICT (dir) DO UPDATE SET data = excluded.data",
        params![key(&owned.dir), stored.to_json().to_string()],
    )
    .map_err(database::err)?;
    Ok(())
}

pub fn remove(db: &Connection, dir: &Path) -> Result<(), String> {
    db.execute("DELETE FROM projects WHERE dir = ?1", params![key(dir)])
        .map_err(database::err)?;
    Ok(())
}

pub fn all(db: &Connection) -> Result<Vec<Owned>, String> {
    let mut query = db
        .prepare("SELECT data FROM projects ORDER BY dir")
        .map_err(database::err)?;
    let rows = query
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(database::err)?;
    Ok(rows
        .flatten()
        .filter_map(|t| serde_json::from_str::<Value>(&t).ok())
        .map(|v| Owned::from_json(&v))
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
        let mut row = Owned::new(Path::new("/p"));
        row.name = Some("engineering".into());
        row.claude_mcp = vec!["a".into()];
        row.claude_old = Some(json!([{ "path": ["x"], "had": false, "value": null }, { "path": ["y"], "had": true, "value": "tok" }]));
        let k = [3u8; 32];
        save(&db, &row, Some(&k)).unwrap();
        let back = load(&db, Path::new("/p")).unwrap().unwrap();
        assert!(back.sealed() && !back.plain_old());
        assert_eq!(back.claude_old.as_ref().unwrap()[0]["path"], json!(["x"]));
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
        let mut row = Owned::new(&top);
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
