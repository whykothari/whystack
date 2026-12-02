use rusqlite::Connection;
use std::path::{Path, PathBuf};

pub const FILE: &str = "whystack.db";

const SCHEMA: &[&str] = &["CREATE TABLE secrets (
        service TEXT NOT NULL,
        account TEXT NOT NULL,
        nonce BLOB NOT NULL,
        data BLOB NOT NULL,
        PRIMARY KEY (service, account)
    );
    CREATE TABLE update_jobs (
        port INTEGER NOT NULL,
        id TEXT NOT NULL,
        name TEXT NOT NULL,
        lane TEXT NOT NULL,
        state TEXT NOT NULL,
        output TEXT NOT NULL,
        started INTEGER NOT NULL,
        pgid INTEGER,
        seq INTEGER NOT NULL,
        PRIMARY KEY (port, id)
    );",
    "CREATE TABLE projects (
        dir TEXT PRIMARY KEY,
        data TEXT NOT NULL
    );
    CREATE TABLE records (
        id INTEGER PRIMARY KEY,
        project TEXT NOT NULL,
        kind TEXT NOT NULL,
        mode TEXT,
        state TEXT NOT NULL,
        started INTEGER NOT NULL,
        finished INTEGER,
        acts TEXT NOT NULL,
        before TEXT,
        note TEXT
    );
    CREATE INDEX records_project ON records (project, id);
    CREATE TABLE record_files (
        record INTEGER NOT NULL,
        path TEXT NOT NULL,
        kind TEXT NOT NULL,
        old_hash TEXT,
        new_hash TEXT,
        nonce BLOB,
        data BLOB,
        PRIMARY KEY (record, path)
    );"];

pub fn path_in(dir: &Path) -> PathBuf {
    dir.join(FILE)
}

pub fn open_in(dir: &Path) -> Result<Connection, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot make the state folder: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }
    let db = Connection::open(path_in(dir)).map_err(|e| format!("cannot open the store: {e}"))?;
    setup(&db)?;
    Ok(db)
}

pub fn open() -> Result<Connection, String> {
    open_in(&crate::mac::state_dir()?)
}

fn setup(db: &Connection) -> Result<(), String> {
    db.busy_timeout(std::time::Duration::from_secs(10))
        .map_err(|e| e.to_string())?;
    db.pragma_update(None, "journal_mode", "WAL")
        .map_err(|e| e.to_string())?;
    db.pragma_update(None, "synchronous", "FULL")
        .map_err(|e| e.to_string())?;
    if cfg!(target_os = "macos") {
        db.pragma_update(None, "checkpoint_fullfsync", "ON")
            .map_err(|e| e.to_string())?;
    }
    let version: i64 = db
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .map_err(|e| e.to_string())?;
    for (at, step) in SCHEMA.iter().enumerate().skip(version.max(0) as usize) {
        let tx = db.unchecked_transaction().map_err(|e| e.to_string())?;
        tx.execute_batch(step)
            .and_then(|_| tx.pragma_update(None, "user_version", at as i64 + 1))
            .and_then(|_| tx.commit())
            .map_err(|e| format!("cannot update the store: {e}"))?;
    }
    Ok(())
}

pub fn err(e: rusqlite::Error) -> String {
    format!("the store failed: {e}")
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("whystack-store-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn opens_twice_with_wal() {
        let dir = scratch("open");
        let db = open_in(&dir).unwrap();
        let mode: String = db
            .pragma_query_value(None, "journal_mode", |r| r.get(0))
            .unwrap();
        assert_eq!(mode, "wal");
        drop(db);
        let db = open_in(&dir).unwrap();
        let version: i64 = db
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(version, SCHEMA.len() as i64);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
