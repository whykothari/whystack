use rusqlite::Connection;
use std::path::{Path, PathBuf};

pub const FILE: &str = "whystack.db";

const SCHEMA: &[&str] = &["CREATE TABLE IF NOT EXISTS secrets (
        service TEXT NOT NULL,
        account TEXT NOT NULL,
        nonce BLOB NOT NULL,
        data BLOB NOT NULL,
        PRIMARY KEY (service, account)
    );
    CREATE TABLE IF NOT EXISTS update_jobs (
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
    );
    CREATE TABLE project_modes (
        dir TEXT PRIMARY KEY,
        data BLOB NOT NULL
    );
    CREATE TABLE mode_history (
        id INTEGER PRIMARY KEY,
        project TEXT NOT NULL,
        kind TEXT NOT NULL,
        mode TEXT,
        state TEXT NOT NULL,
        started INTEGER NOT NULL,
        finished INTEGER,
        acts BLOB NOT NULL,
        before BLOB,
        note TEXT,
        files BLOB NOT NULL
    );
    CREATE INDEX mode_history_project ON mode_history (project, id);
    CREATE TABLE device_history (
        id INTEGER PRIMARY KEY,
        project TEXT NOT NULL,
        kind TEXT NOT NULL,
        mode TEXT,
        state TEXT NOT NULL,
        started INTEGER NOT NULL,
        finished INTEGER,
        acts BLOB NOT NULL,
        before BLOB,
        note TEXT,
        files BLOB NOT NULL
    );
    CREATE INDEX device_history_project ON device_history (project, id);
    CREATE TABLE plugin_history (
        id INTEGER PRIMARY KEY,
        project TEXT NOT NULL,
        kind TEXT NOT NULL,
        mode TEXT,
        state TEXT NOT NULL,
        started INTEGER NOT NULL,
        finished INTEGER,
        acts BLOB NOT NULL,
        before BLOB,
        note TEXT,
        files BLOB NOT NULL
    );
    CREATE INDEX plugin_history_project ON plugin_history (project, id);
    CREATE TABLE server_history (
        id INTEGER PRIMARY KEY,
        project TEXT NOT NULL,
        kind TEXT NOT NULL,
        mode TEXT,
        state TEXT NOT NULL,
        started INTEGER NOT NULL,
        finished INTEGER,
        acts BLOB NOT NULL,
        before BLOB,
        note TEXT,
        files BLOB NOT NULL
    );
    CREATE INDEX server_history_project ON server_history (project, id);",
    "ALTER TABLE update_jobs ADD COLUMN spawned INTEGER;",
    "CREATE TABLE IF NOT EXISTS device_links (
        path TEXT PRIMARY KEY,
        target TEXT NOT NULL
    );"];

pub fn path_in(dir: &Path) -> PathBuf {
    dir.join(FILE)
}

const OLD_TABLES: &str = "DROP TABLE IF EXISTS record_files;
    DROP TABLE IF EXISTS records;
    DROP TABLE IF EXISTS projects;";

pub fn open_in(dir: &Path) -> Result<Connection, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot make the state folder: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }
    let held = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("store.lock"))
        .and_then(|f| f.lock().map(|_| f))
        .map_err(|e| format!("cannot take the store lock: {e}"))?;
    let db = Connection::open(path_in(dir)).map_err(|e| format!("cannot open the store: {e}"))?;
    setup(&db)?;
    drop(held);
    Ok(db)
}

pub fn open_preview(dir: &Path) -> Result<Connection, String> {
    if path_in(dir).is_file() {
        return open_in(dir);
    }
    let db = Connection::open_in_memory().map_err(|e| format!("cannot open the store: {e}"))?;
    setup(&db)?;
    Ok(db)
}

pub fn open() -> Result<Connection, String> {
    open_in(&crate::whystack_folders::state_dir()?)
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
    let tx = rusqlite::Transaction::new_unchecked(db, rusqlite::TransactionBehavior::Immediate)
        .map_err(|e| format!("cannot update the store: {e}"))?;
    let mut version: i64 = tx
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .map_err(|e| e.to_string())?;
    let modes: i64 = tx
        .query_row("SELECT count(*) FROM sqlite_master WHERE name = 'project_modes'", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if version > 0 && modes == 0 {
        tx.execute_batch(OLD_TABLES).map_err(|e| format!("cannot update the store: {e}"))?;
        version = 0;
    }
    for (at, step) in SCHEMA.iter().enumerate().skip(version.max(0) as usize) {
        tx.execute_batch(step)
            .or_else(|e| if e.to_string().contains("duplicate column name") { Ok(()) } else { Err(e) })
            .and_then(|_| tx.pragma_update(None, "user_version", at as i64 + 1))
            .map_err(|e| format!("cannot update the store: {e}"))?;
    }
    tx.commit().map_err(|e| format!("cannot update the store: {e}"))?;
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
    fn an_older_store_starts_the_tables_again() {
        let dir = scratch("older");
        let db = open_in(&dir).unwrap();
        db.execute_batch("DROP TABLE project_modes; DROP TABLE mode_history; DROP TABLE device_history; DROP TABLE plugin_history; DROP TABLE server_history; CREATE TABLE records (id INTEGER); INSERT INTO secrets VALUES ('s', 'a', x'00', x'00');")
            .unwrap();
        drop(db);
        let db = open_in(&dir).unwrap();
        let count = |sql: &str| db.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();
        assert_eq!(count("SELECT count(*) FROM sqlite_master WHERE name = 'project_modes'"), 1);
        assert_eq!(count("SELECT count(*) FROM sqlite_master WHERE name = 'records'"), 0);
        assert_eq!(count("SELECT count(*) FROM secrets"), 1);
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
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

    #[test]
    fn first_opens_at_once_all_work() {
        let dir = scratch("race");
        let runs: Vec<_> = (0..8)
            .map(|_| {
                let dir = dir.clone();
                std::thread::spawn(move || open_in(&dir).map(|_| ()))
            })
            .collect();
        for run in runs {
            assert_eq!(run.join().unwrap(), Ok(()));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
