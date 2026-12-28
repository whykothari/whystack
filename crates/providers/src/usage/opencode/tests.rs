use super::*;
use std::fs;

const DAY: u64 = 1;
const AT: u64 = DAY * DAY_MS + 1000;

const TABLES: &str = "
    CREATE TABLE session_v2 (id TEXT, parent_id TEXT, fork_session_id TEXT, directory TEXT, model TEXT, time_created INTEGER);
    CREATE TABLE session_message (id TEXT, session_id TEXT, type TEXT, seq INTEGER, time_created INTEGER, data TEXT);
    CREATE TABLE session_part (message_id TEXT, session_id TEXT, ordinal INTEGER, type TEXT, time_created INTEGER, data TEXT);
    INSERT INTO session_v2 VALUES ('main', NULL, NULL, '/nowhere', '{\"id\":\"gpt-6\",\"providerID\":\"openai\"}', 0);
    INSERT INTO session_v2 VALUES ('sub', 'main', NULL, '/nowhere', NULL, 0);";

fn home(name: &str) -> PathBuf {
    let home = std::env::temp_dir().join(format!("whystack-opencode-{name}-{}", std::process::id()));
    fs::create_dir_all(home.join(".local/share/opencode")).unwrap();
    home
}

fn message(db: &Connection, id: &str, session: &str, kind: &str, at: u64, data: &str) {
    db.execute("INSERT INTO session_message VALUES (?1, ?2, ?3, 0, ?4, ?5)", (id, session, kind, at as i64, data))
        .unwrap();
}

fn part(db: &Connection, message: &str, data: &str) {
    db.execute("INSERT INTO session_part VALUES (?1, 's', 0, 'tool', ?2, ?3)", (message, AT as i64, data)).unwrap();
}

#[test]
fn reads_tokens_and_skills_from_the_database() {
    let home = home("read");
    let db = Connection::open(home.join(".local/share/opencode/opencode.db")).unwrap();
    db.execute_batch(TABLES).unwrap();
    let answer = r#"{"model":{"id":"claude-sonnet-5","providerID":"anthropic"},"tokens":{"input":10,"output":20,"reasoning":5,"cache":{"read":300,"write":40}},"content":[{"type":"tool","id":"c1","name":"skill","state":{"status":"completed","input":{"id":"a"},"metadata":{"directory":"/nowhere/skills/a"}}}]}"#;
    message(&db, "m1", "main", "assistant", AT, answer);
    message(&db, "m2", "main", "assistant", AT, "{broken");
    message(&db, "m3", "main", "compaction", AT, r#"{"tokens":{"input":1,"output":2}}"#);
    message(&db, "m4", "main", "skill", AT, r#"{"skill":"b","name":"b"}"#);
    message(&db, "m5", "sub", "assistant", AT, answer);
    message(&db, "m6", "main", "assistant", 5, answer);
    part(
        &db,
        "m1",
        r#"{"type":"tool","id":"c1","name":"skill","state":{"status":"completed","input":{"id":"a"},"metadata":{"directory":"/nowhere/skills/a"}}}"#,
    );
    part(
        &db,
        "m1",
        r#"{"type":"tool","id":"c2","name":"shell","state":{"status":"completed","input":{"command":"cat skills/c/SKILL.md"}}}"#,
    );
    part(&db, "m1", "{broken");
    let read = sessions(&home, DAY * DAY_MS);
    assert_eq!(read.len(), 2);
    let main = &read[0];
    assert_eq!((main.child, main.dir.as_path()), (false, Path::new("/nowhere")));
    let recs: Vec<(&str, [u64; 6])> = main.recs.iter().map(|r| (r.model.as_str(), r.tokens)).collect();
    assert_eq!(recs, [("claude-sonnet-5", [10, 300, 40, 0, 25, 5]), ("gpt-6", [1, 0, 0, 0, 2, 0])]);
    assert_eq!(main.recs[0].hour, 24);
    let skills = main.counts.since(DAY).skills;
    let mut names: Vec<(&str, u64)> = skills.iter().map(|(k, n)| (k.as_str(), *n)).collect();
    names.sort_unstable();
    assert_eq!(names, [("/nowhere/skills/a", 1), ("/nowhere/skills/c", 1), ("b", 1)]);
    assert!(read[1].child);
    fs::remove_dir_all(&home).unwrap();
}

#[test]
fn leaves_out_the_copied_messages_of_a_fork() {
    let home = home("fork");
    let db = Connection::open(home.join(".local/share/opencode/opencode.db")).unwrap();
    db.execute_batch(TABLES).unwrap();
    db.execute("INSERT INTO session_v2 VALUES ('fork', NULL, 'main', '/p', NULL, ?1)", [AT as i64 + 100]).unwrap();
    let data = |at: u64| format!(r#"{{"model":{{"id":"m"}},"tokens":{{"input":7}},"time":{{"created":{at}}}}}"#);
    message(&db, "f1", "fork", "assistant", AT + 100, &data(AT));
    message(&db, "f2", "fork", "assistant", AT + 200, &data(AT + 200));
    let read = sessions(&home, 0);
    assert_eq!(read.iter().map(|s| s.recs.len()).collect::<Vec<_>>(), [1]);
    fs::remove_dir_all(&home).unwrap();
}

#[test]
fn skips_a_missing_locked_or_strange_database() {
    let home = home("skip");
    assert!(sessions(&home, 0).is_empty());
    let path = home.join(".local/share/opencode/opencode.db");
    let db = Connection::open(&path).unwrap();
    db.execute_batch(TABLES).unwrap();
    db.execute_batch("BEGIN EXCLUSIVE").unwrap();
    assert!(sessions(&home, 0).is_empty());
    drop(db);
    fs::write(&path, "not a database").unwrap();
    assert!(sessions(&home, 0).is_empty());
    fs::remove_dir_all(&home).unwrap();
}
