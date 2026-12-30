use rusqlite::Connection;
use std::path::{Path, PathBuf};

pub const FILE: &str = "whystack.db";

const SCHEMA: &[&str] = &[
    "CREATE TABLE IF NOT EXISTS secrets (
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
    );",
    "CREATE TABLE day_one (
        path TEXT PRIMARY KEY,
        base BLOB NOT NULL,
        last BLOB NOT NULL,
        folders BLOB NOT NULL,
        made INTEGER NOT NULL
    );",
];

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
    let held =
        crate::run_lock::wait(&dir.join("store.lock")).map_err(|e| format!("cannot take the store lock: {e}"))?;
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

pub fn open_to_read(dir: &Path) -> Result<Option<Connection>, String> {
    let path = path_in(dir);
    if !path.try_exists().map_err(|e| e.to_string())? {
        return Ok(None);
    }
    let db = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(err)?;
    refuse_old(&db)?;
    Ok(Some(db))
}

pub fn open() -> Result<Connection, String> {
    open_in(&crate::whystack_folders::state_dir()?)
}

fn refuse_old(db: &Connection) -> Result<i64, String> {
    let version: i64 = db.pragma_query_value(None, "user_version", |r| r.get(0)).map_err(err)?;
    if version > 0 && !db.table_exists(None, "project_modes").map_err(err)? {
        return Err(format!(
            "{} is from an old whystack version that this version cannot read. Move the file to another folder, then try again. Do not delete it, because it can hold saved secrets. whystack starts a new file, so add those secrets again.",
            db.path().unwrap_or(FILE)
        ));
    }
    Ok(version)
}

fn setup(db: &Connection) -> Result<(), String> {
    db.busy_timeout(std::time::Duration::from_secs(10)).map_err(|e| e.to_string())?;
    db.pragma_update(None, "journal_mode", "WAL").map_err(|e| e.to_string())?;
    db.pragma_update(None, "synchronous", "FULL").map_err(|e| e.to_string())?;
    if cfg!(target_os = "macos") {
        db.pragma_update(None, "checkpoint_fullfsync", "ON").map_err(|e| e.to_string())?;
    }
    let tx = rusqlite::Transaction::new_unchecked(db, rusqlite::TransactionBehavior::Immediate)
        .map_err(|e| format!("cannot update the store: {e}"))?;
    let version = refuse_old(&tx)?;
    for (at, step) in SCHEMA.iter().enumerate().skip(version.max(0) as usize) {
        tx.execute_batch(step)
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
        let dir = std::env::temp_dir().join(format!("whystack-store-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn opens_twice_with_wal() {
        let dir = scratch("open");
        let db = open_in(&dir).unwrap();
        let mode: String = db.pragma_query_value(None, "journal_mode", |r| r.get(0)).unwrap();
        assert_eq!(mode, "wal");
        drop(db);
        let db = open_in(&dir).unwrap();
        let version: i64 = db.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
        assert_eq!(version, SCHEMA.len() as i64);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_store_from_an_old_version_says_what_to_do() {
        let dir = scratch("old");
        open_in(&dir).unwrap().execute_batch("DROP TABLE project_modes;").unwrap();
        let said = open_in(&dir).unwrap_err();
        assert!(
            said.contains(FILE) && said.contains("old whystack version") && said.contains("Move the file"),
            "{said}"
        );
        assert_eq!(open_to_read(&dir).unwrap_err(), said);
        std::fs::rename(path_in(&dir), dir.join("moved.db")).unwrap();
        assert!(open_in(&dir).is_ok());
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
