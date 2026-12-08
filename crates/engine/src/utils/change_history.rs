use super::*;
use std::io::Write as _;
use whystack_base::{database, encryption};
use rusqlite::{OptionalExtension, params};

pub const PENDING: &str = "pending";
pub const DONE: &str = "done";
pub const UNDONE: &str = "undone";
pub const ROLLED_BACK: &str = "rolled back";

pub struct Entry {
    pub path: PathBuf,
    pub kind: String,
    pub old_hash: Option<String>,
    pub new_hash: Option<String>,
    pub data: Option<Value>,
    pub lost: bool,
}

pub struct Row {
    pub id: i64,
    pub project: String,
    pub kind: String,
    pub mode: Option<String>,
    pub state: String,
    pub started: i64,
    pub acts: Value,
    pub before: Option<Value>,
}

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

pub fn key(state: &Path) -> Option<[u8; 32]> {
    if encryption::off() {
        return None;
    }
    encryption::key_for(state).ok()
}

pub fn begin(
    db: &Connection,
    project: &str,
    kind: &str,
    mode: Option<&str>,
    acts: &[Act],
    before: Option<Value>,
) -> Result<i64, String> {
    let acts = Value::Array(acts.iter().map(Act::to_json).collect());
    db.execute(
        "INSERT INTO records (project, kind, mode, state, started, acts, before) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![project, kind, mode, PENDING, now(), acts.to_string(), before.map(|b| b.to_string())],
    )
    .map_err(database::err)?;
    Ok(db.last_insert_rowid())
}

pub fn add(db: &Connection, id: i64, entry: &Entry, key: Option<&[u8; 32]>) -> Result<(), String> {
    let sealed = match (key, &entry.data) {
        (Some(key), Some(data)) => Some(encryption::seal(key, data.to_string().as_bytes())?),
        _ => None,
    };
    let (nonce, data) = match sealed {
        Some((n, d)) => (Some(n), Some(d)),
        None => (None, None),
    };
    db.execute(
        "INSERT OR REPLACE INTO record_files (record, path, kind, old_hash, new_hash, nonce, data) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![id, entry.path.display().to_string(), entry.kind, entry.old_hash, entry.new_hash, nonce, data],
    )
    .map_err(database::err)?;
    Ok(())
}

pub fn finish(db: &Connection, id: i64, state: &str, note: Option<&str>) -> Result<(), String> {
    db.execute(
        "UPDATE records SET state = ?2, finished = ?3, note = coalesce(?4, note) WHERE id = ?1",
        params![id, state, now(), note],
    )
    .map_err(database::err)?;
    Ok(())
}

fn row(r: &rusqlite::Row) -> rusqlite::Result<Row> {
    let acts: String = r.get(6)?;
    let before: Option<String> = r.get(7)?;
    Ok(Row {
        id: r.get(0)?,
        project: r.get(1)?,
        kind: r.get(2)?,
        mode: r.get(3)?,
        state: r.get(4)?,
        started: r.get(5)?,
        acts: serde_json::from_str(&acts).unwrap_or(json!([])),
        before: before.and_then(|b| serde_json::from_str(&b).ok()),
    })
}

const COLUMNS: &str = "id, project, kind, mode, state, started, acts, before";

pub fn list(db: &Connection, project: &str) -> Result<Vec<Row>, String> {
    let mut query = db
        .prepare(&format!("SELECT {COLUMNS} FROM records WHERE project = ?1 ORDER BY id DESC LIMIT 50"))
        .map_err(database::err)?;
    let rows = query.query_map(params![project], row).map_err(database::err)?;
    Ok(rows.flatten().collect())
}

pub fn newest(db: &Connection, project: &str) -> Result<Option<Row>, String> {
    db.query_row(
        &format!("SELECT {COLUMNS} FROM records WHERE project = ?1 AND state != ?2 ORDER BY id DESC LIMIT 1"),
        params![project, ROLLED_BACK],
        row,
    )
    .optional()
    .map_err(database::err)
}

pub fn pending(db: &Connection) -> Result<Vec<i64>, String> {
    let mut query = db
        .prepare("SELECT id FROM records WHERE state = ?1")
        .map_err(database::err)?;
    let rows = query.query_map(params![PENDING], |r| r.get(0)).map_err(database::err)?;
    Ok(rows.flatten().collect())
}

pub fn entries(db: &Connection, id: i64, key: Option<&[u8; 32]>) -> Result<Vec<Entry>, String> {
    let mut query = db
        .prepare("SELECT path, kind, old_hash, new_hash, nonce, data FROM record_files WHERE record = ?1 ORDER BY rowid")
        .map_err(database::err)?;
    let rows = query
        .query_map(params![id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, Option<String>>(3)?,
                r.get::<_, Option<Vec<u8>>>(4)?,
                r.get::<_, Option<Vec<u8>>>(5)?,
            ))
        })
        .map_err(database::err)?;
    let mut out = Vec::new();
    for found in rows.flatten() {
        let (path, kind, old_hash, new_hash, nonce, data) = found;
        let (data, lost) = match (nonce, data) {
            (Some(n), Some(d)) => {
                let key = key.ok_or_else(|| {
                    format!("cannot read the undo copy of {path}: the vault key is not available. Nothing changed")
                })?;
                let data: Option<Value> = encryption::open(key, &n, &d).ok().and_then(|plain| serde_json::from_slice(&plain).ok());
                let lost = data.is_none();
                (data, lost)
            }
            _ => (None, false),
        };
        out.push(Entry {
            path: PathBuf::from(path),
            kind,
            old_hash,
            new_hash,
            data,
            lost,
        });
    }
    Ok(out)
}

pub fn has_copies(db: &Connection, id: i64) -> bool {
    db.query_row(
        "SELECT count(*) FROM record_files WHERE record = ?1 AND data IS NOT NULL",
        params![id],
        |r| r.get::<_, i64>(0),
    )
    .is_ok_and(|n| n > 0)
}

pub fn drop_copies(db: &Connection, project: &str, keep: Option<i64>) -> Result<(), String> {
    db.execute(
        "UPDATE record_files SET nonce = NULL, data = NULL WHERE record IN (SELECT id FROM records WHERE project = ?1 AND id != ?2)",
        params![project, keep.unwrap_or(-1)],
    )
    .map_err(database::err)?;
    Ok(())
}

pub fn to_json(db: &Connection, r: &Row, undo: bool) -> Value {
    let mut query = db
        .prepare("SELECT path, kind FROM record_files WHERE record = ?1 ORDER BY rowid")
        .ok();
    let files: Vec<Value> = query
        .as_mut()
        .and_then(|q| {
            q.query_map(params![r.id], |row| {
                Ok(json!({ "path": short(Path::new(&row.get::<_, String>(0)?)), "kind": row.get::<_, String>(1)? }))
            })
            .ok()
            .map(|rows| rows.flatten().collect())
        })
        .unwrap_or_default();
    json!({ "id": r.id, "kind": r.kind, "mode": r.mode, "state": r.state, "at": r.started,
        "files": files, "acts": r.acts, "undo": undo })
}

pub fn changelog(state: &Path, log: &[(PathBuf, String, String)]) {
    if log.is_empty() {
        return;
    }
    let stamp = run_program::run_ok(Spec::new("date").arg("+%Y-%m-%d %H:%M")).unwrap_or_default();
    let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(state.join("changelog")) else {
        return;
    };
    for (path, from, text) in log {
        let _ = writeln!(file, "{}\t{}\t{}\t{from}\t{text}", stamp.trim(), part_of(path), short(path));
    }
}

pub fn part_of(path: &Path) -> &'static str {
    let p = path.display().to_string();
    let has = |s: &str| p.contains(s);
    if has("roles/") || has("tools/") || has("/.agents/skills/") || has("/.claude/skills/") {
        "skills"
    } else if p.ends_with("agents/stack.toml") {
        "stack"
    } else if has("agents/styles/") || has("/output-styles/") {
        "styles"
    } else if has("agents/claude/") || has("/.claude/") {
        "claude"
    } else if has("/.codex/") {
        "codex"
    } else if p.ends_with("agents/AGENTS.md") {
        "agents"
    } else if has("mods/") || has(".claude-plugin/") {
        "mods"
    } else {
        "repo"
    }
}
