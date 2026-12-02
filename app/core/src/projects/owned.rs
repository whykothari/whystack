use crate::store;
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
    pub claude_keys: Option<Value>,
    pub claude_mcp: Vec<String>,
    pub claude_off: Vec<String>,
    pub copilot_off: Vec<String>,
    pub cursor_off: Vec<String>,
    pub codex_trust: bool,
    pub codex_file: bool,
}

fn list(value: &Value) -> Vec<String> {
    crate::stack::rules::strings(value)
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
            claude_keys: some(&v["claude_keys"]),
            claude_mcp: list(&v["claude_mcp"]),
            claude_off: list(&v["claude_off"]),
            copilot_off: list(&v["copilot_off"]),
            cursor_off: list(&v["cursor_off"]),
            codex_trust: v["codex_trust"] == Value::Bool(true),
            codex_file: v["codex_file"] == Value::Bool(true),
        }
    }

    pub fn has_mode(&self) -> bool {
        self.name.is_some()
    }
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
        .map_err(store::err)?;
    Ok(found
        .and_then(|t| serde_json::from_str(&t).ok())
        .map(|v| Owned::from_json(&v)))
}

pub fn save(db: &Connection, owned: &Owned) -> Result<(), String> {
    db.execute(
        "INSERT INTO projects (dir, data) VALUES (?1, ?2)
         ON CONFLICT (dir) DO UPDATE SET data = excluded.data",
        params![key(&owned.dir), owned.to_json().to_string()],
    )
    .map_err(store::err)?;
    Ok(())
}

pub fn remove(db: &Connection, dir: &Path) -> Result<(), String> {
    db.execute("DELETE FROM projects WHERE dir = ?1", params![key(dir)])
        .map_err(store::err)?;
    Ok(())
}

pub fn all(db: &Connection) -> Result<Vec<Owned>, String> {
    let mut query = db
        .prepare("SELECT data FROM projects ORDER BY dir")
        .map_err(store::err)?;
    let rows = query
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(store::err)?;
    Ok(rows
        .flatten()
        .filter_map(|t| serde_json::from_str::<Value>(&t).ok())
        .map(|v| Owned::from_json(&v))
        .collect())
}

pub fn applied_in(state: &Path, start: &Path, stop: &Path) -> Option<(PathBuf, String)> {
    let file = state.join(store::FILE);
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
    let stop = crate::setup::home().and_then(|h| std::fs::canonicalize(h).ok())?;
    applied_in(&crate::mac::state_dir().ok()?, &start, &stop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_a_row_per_project() {
        let dir = std::env::temp_dir().join(format!("whystack-owned-{}", std::process::id()));
        let db = store::open_in(&dir).unwrap();
        let mut row = Owned::new(Path::new("/p"));
        row.name = Some("engineering".into());
        row.claude_mcp = vec!["a".into()];
        row.claude_old = Some(json!([{ "path": ["x"], "had": false, "value": null }]));
        save(&db, &row).unwrap();
        assert_eq!(load(&db, Path::new("/p")).unwrap(), Some(row.clone()));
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
        let db = store::open_in(&state).unwrap();
        let mut row = Owned::new(&top);
        row.name = Some("design".into());
        save(&db, &row).unwrap();
        let stop = dir.join("home");
        assert_eq!(applied_in(&state, &top.join("a/b"), &stop), Some((top.clone(), "design".into())));
        std::fs::create_dir_all(top.join("a/.git")).unwrap();
        assert_eq!(applied_in(&state, &top.join("a/b"), &stop), None);
        assert_eq!(applied_in(&dir.join("none"), &top, &stop), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
