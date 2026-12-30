use super::secret_values;
use super::*;
use rusqlite::{OptionalExtension, params};
use std::io::Write as _;
use whystack_base::{database, encryption};
use whystack_providers::agents::seconds_now;

pub const PENDING: &str = "pending";
pub const DONE: &str = "done";
pub const UNDONE: &str = "undone";
pub const ROLLED_BACK: &str = "rolled back";

const CRASHED: &str = "a crash left it pending";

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
    pub table: String,
    pub state: String,
    pub before: Option<Value>,
}

pub fn now() -> i64 {
    seconds_now() as i64
}

pub fn key(state: &Path) -> Option<[u8; 32]> {
    if encryption::off() {
        return None;
    }
    encryption::key_for(state).ok()
}

pub fn found_key(state: &Path) -> Option<[u8; 32]> {
    if encryption::off() {
        return None;
    }
    match encryption::find_key(state) {
        Ok(Some(key)) => Some(key),
        Ok(None) => encryption::random(32).ok().and_then(|b| b.try_into().ok()),
        Err(_) => None,
    }
}

fn tables(db: &Connection) -> Vec<String> {
    let found =
        db.prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name GLOB '*_history' ORDER BY name");
    found.and_then(|mut q| q.query_map([], |r| r.get(0)).map(|rows| rows.flatten().collect())).unwrap_or_default()
}

fn table_of(db: &Connection, id: i64) -> Result<String, String> {
    for table in tables(db) {
        let found = db
            .query_row(&format!("SELECT 1 FROM {table} WHERE id = ?1"), params![id], |_| Ok(()))
            .optional()
            .map_err(database::err)?;
        if found.is_some() {
            return Ok(table);
        }
    }
    Err(format!("no change {id} in the history"))
}

fn next_id(db: &Connection) -> Result<i64, String> {
    let mut top = 0;
    for table in tables(db) {
        let max: Option<i64> =
            db.query_row(&format!("SELECT max(id) FROM {table}"), [], |r| r.get(0)).map_err(database::err)?;
        top = top.max(max.unwrap_or(0));
    }
    Ok(top + 1)
}

fn files_of(db: &Connection, id: i64) -> Result<(String, Vec<Value>), String> {
    let table = table_of(db, id)?;
    let text: String = db
        .query_row(&format!("SELECT json(files) FROM {table} WHERE id = ?1"), params![id], |r| r.get(0))
        .map_err(database::err)?;
    let files = serde_json::from_str::<Vec<Value>>(&text).unwrap_or_default();
    Ok((table, files))
}

fn set_files(db: &Connection, table: &str, id: i64, files: &[Value]) -> Result<(), String> {
    db.execute(
        &format!("UPDATE {table} SET files = jsonb(?2) WHERE id = ?1"),
        params![id, Value::Array(files.to_vec()).to_string()],
    )
    .map_err(database::err)?;
    Ok(())
}

pub fn begin(
    db: &Connection,
    table: &str,
    project: &str,
    kind: &str,
    mode: Option<&str>,
    acts: &[Act],
    before: Option<Value>,
) -> Result<i64, String> {
    let id = next_id(db)?;
    let acts = Value::Array(acts.iter().map(Act::to_json).collect());
    db.execute(
        &format!(
            "INSERT INTO {table} (id, project, kind, mode, state, started, acts, before, files)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, jsonb(?7), jsonb(?8), jsonb('[]'))"
        ),
        params![id, project, kind, mode, PENDING, now(), acts.to_string(), before.map(|b| b.to_string())],
    )
    .map_err(database::err)?;
    Ok(id)
}

pub fn set_undo(db: &Connection, id: i64, n: usize, undo: &run_acts::Undo) -> Result<(), String> {
    let table = table_of(db, id)?;
    db.execute(
        &format!("UPDATE {table} SET acts = jsonb_set(acts, ?2, jsonb(?3)) WHERE id = ?1"),
        params![id, format!("$[{n}].undo"), undo.to_json().to_string()],
    )
    .map_err(database::err)?;
    Ok(())
}

pub fn started(db: &Connection, id: i64) -> Result<i64, String> {
    let table = table_of(db, id)?;
    db.query_row(&format!("SELECT started FROM {table} WHERE id = ?1"), params![id], |r| r.get(0))
        .map_err(database::err)
}

fn act_rows(db: &Connection, id: i64) -> Result<Vec<Value>, String> {
    let table = table_of(db, id)?;
    let text: String = db
        .query_row(&format!("SELECT json(acts) FROM {table} WHERE id = ?1"), params![id], |r| r.get(0))
        .map_err(database::err)?;
    Ok(serde_json::from_str(&text).unwrap_or_default())
}

pub fn undos(db: &Connection, id: i64) -> Result<Vec<run_acts::Undo>, String> {
    Ok(act_rows(db, id)?.iter().filter_map(|a| run_acts::Undo::from_json(&a["undo"])).collect())
}

pub fn acts(db: &Connection, id: i64) -> Result<Vec<Act>, String> {
    Ok(act_rows(db, id)?.iter().filter_map(Act::from_json).collect())
}

pub fn add(db: &Connection, id: i64, entry: &Entry, key: Option<&[u8; 32]>) -> Result<(), String> {
    let data = match (key, &entry.data) {
        (_, None) => Value::Null,
        (key, Some(data)) => {
            let found = secret_values::secret_copy(&entry.path, data);
            match key {
                Some(key) if found.old || found.new => encryption::seal_value(key, data)?,
                None if found.old || found.new => Value::Null,
                _ => data.clone(),
            }
        }
    };
    let path = entry.path.display().to_string();
    let (table, mut files) = files_of(db, id)?;
    files.retain(|f| f["path"] != path.as_str());
    files.push(json!({ "path": path, "kind": entry.kind, "old_hash": entry.old_hash, "new_hash": entry.new_hash, "data": data }));
    set_files(db, &table, id, &files)
}

pub fn finish(db: &Connection, id: i64, state: &str, note: Option<&str>) -> Result<(), String> {
    let table = table_of(db, id)?;
    db.execute(
        &format!("UPDATE {table} SET state = ?2, finished = ?3, note = coalesce(?4, note) WHERE id = ?1"),
        params![id, state, now(), note],
    )
    .map_err(database::err)?;
    Ok(())
}

pub fn finish_crashed(db: &Connection, id: i64, left: Option<&str>) -> Result<(), String> {
    let note = left.map_or(CRASHED.to_string(), |left| format!("{CRASHED}, {left}"));
    finish(db, id, ROLLED_BACK, Some(&note))
}

pub fn crash_left_files(db: &Connection, table: &str, kind: &str) -> Result<bool, String> {
    let note: Option<Option<String>> = db
        .query_row(&format!("SELECT note FROM {table} WHERE kind = ?1 ORDER BY id DESC LIMIT 1"), params![kind], |r| {
            r.get(0)
        })
        .optional()
        .map_err(database::err)?;
    Ok(note.flatten().is_some_and(|note| note.starts_with(CRASHED) && note != CRASHED))
}

fn row(r: &rusqlite::Row, table: &str) -> rusqlite::Result<Row> {
    let before: Option<String> = r.get(2)?;
    Ok(Row {
        id: r.get(0)?,
        table: table.to_string(),
        state: r.get(1)?,
        before: before.and_then(|b| serde_json::from_str(&b).ok()),
    })
}

const COLUMNS: &str = "id, state, json(before)";

fn rows(db: &Connection, filter: &str, project: &str) -> Result<Vec<Row>, String> {
    let mut out = Vec::new();
    for table in tables(db) {
        let mut query =
            db.prepare(&format!("SELECT {COLUMNS} FROM {table} WHERE project = ?1 {filter}")).map_err(database::err)?;
        let found = query.query_map(params![project], |r| row(r, &table)).map_err(database::err)?;
        out.extend(found.flatten());
    }
    out.sort_by_key(|r| std::cmp::Reverse(r.id));
    Ok(out)
}

pub fn newest(db: &Connection, project: &str) -> Result<Option<Row>, String> {
    let filter = format!("AND state != '{ROLLED_BACK}'");
    Ok(rows(db, &filter, project)?.into_iter().next())
}

pub fn pending(db: &Connection) -> Result<Vec<i64>, String> {
    let mut out = Vec::new();
    for table in tables(db) {
        let mut query = db.prepare(&format!("SELECT id FROM {table} WHERE state = ?1")).map_err(database::err)?;
        let found = query.query_map(params![PENDING], |r| r.get::<_, i64>(0)).map_err(database::err)?;
        out.extend(found.flatten());
    }
    Ok(out)
}

pub fn entries(db: &Connection, id: i64, key: Option<&[u8; 32]>) -> Result<Vec<Entry>, String> {
    let (_, files) = files_of(db, id)?;
    let mut out = Vec::new();
    for f in files {
        let path = f["path"].as_str().unwrap_or_default().to_string();
        let (data, lost) = if encryption::is_sealed(&f["data"]) {
            let key = key.ok_or_else(|| {
                format!("cannot read the undo copy of {path}: the vault key is not available. Nothing changed")
            })?;
            let data = encryption::open_value(key, &f["data"]);
            let lost = data.is_none();
            (data, lost)
        } else {
            (Some(f["data"].clone()).filter(|d| !d.is_null()), false)
        };
        let text = |name: &str| f[name].as_str().map(str::to_string);
        out.push(Entry {
            path: PathBuf::from(path),
            kind: text("kind").unwrap_or_default(),
            old_hash: text("old_hash"),
            new_hash: text("new_hash"),
            data,
            lost,
        });
    }
    Ok(out)
}

pub fn has_copies(db: &Connection, id: i64) -> bool {
    let Ok((_, files)) = files_of(db, id) else {
        return false;
    };
    if files.iter().any(|f| f["data"].is_null()) {
        return false;
    }
    !files.is_empty()
        || undos(db, id)
            .is_ok_and(|u| u.iter().any(|u| !matches!(u, run_acts::Undo::Keep(_) | run_acts::Undo::AfterFail(_))))
}

pub fn drop_copies(db: &Connection, project: &str, keep: Option<i64>) -> Result<(), String> {
    for r in rows(db, "", project)? {
        if Some(r.id) == keep {
            continue;
        }
        let (table, mut files) = files_of(db, r.id)?;
        if files.iter().any(|f| !f["data"].is_null()) {
            for f in &mut files {
                f["data"] = Value::Null;
            }
            set_files(db, &table, r.id, &files)?;
        }
        db.execute(&format!("UPDATE {table} SET before = NULL WHERE id = ?1"), params![r.id]).map_err(database::err)?;
    }
    Ok(())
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
    if has("roles/")
        || has("plugins/")
        || has("skills/")
        || has("hooks/")
        || has("plugin-registry/")
        || has("skill-registry/")
        || has("tools/")
    {
        "skills"
    } else if p.ends_with("agents/stack.toml") {
        "stack"
    } else if has("agents/styles/") || has("output-styles/") {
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
