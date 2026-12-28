use crate::usage::skill_loads::{Counts, DAY_NANOS, Loads, skill_key, tool_reads};
use crate::usage::tokens::{Rec, count, rec};
use rusqlite::{Connection, OpenFlags};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

const DAY_MS: u64 = DAY_NANOS / 1_000_000;

const MESSAGES: &str = "SELECT m.session_id, m.id, m.type, m.time_created, m.data, s.directory, s.model, s.parent_id,
    CASE WHEN s.fork_session_id IS NULL THEN 0 ELSE s.time_created END
    FROM session_message m JOIN session_v2 s ON s.id = m.session_id
    WHERE m.time_created >= ?1 AND m.type IN ('assistant', 'compaction', 'skill') ORDER BY m.time_created";

const TOOLS: &str = "SELECT message_id, data FROM session_part
    WHERE type = 'tool' AND time_created >= ?1 AND json_valid(data)
    AND json_extract(data, '$.name') IN ('skill', 'read', 'shell')";

#[derive(Default)]
pub struct Session {
    pub dir: PathBuf,
    pub child: bool,
    pub recs: Vec<Rec>,
    pub counts: Counts,
}

struct Message {
    session: String,
    id: String,
    kind: String,
    at: u64,
    data: Value,
    dir: PathBuf,
    model: Value,
    child: bool,
}

pub fn sessions(home: &Path, since_ms: u64) -> Vec<Session> {
    read(&home.join(".local/share/opencode/opencode.db"), since_ms).unwrap_or_default()
}

fn read(path: &Path, since_ms: u64) -> rusqlite::Result<Vec<Session>> {
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    db.busy_timeout(Duration::from_secs(1))?;
    let mut tools = tool_parts(&db, since_ms)?;
    let mut out: BTreeMap<String, Session> = BTreeMap::new();
    for message in messages(&db, since_ms)? {
        let session = out.entry(message.session.clone()).or_default();
        session.dir.clone_from(&message.dir);
        session.child = message.child;
        session.recs.extend(tokens(&message));
        let mut calls = tools.remove(&message.id).unwrap_or_default();
        calls.extend(message.data["content"].as_array().into_iter().flatten().cloned());
        let day = session.counts.days.entry(message.at / DAY_MS).or_default();
        add_skills(&mut day.skills, &message, &calls);
    }
    Ok(out.into_values().collect())
}

fn json(text: Option<String>) -> Value {
    text.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn messages(db: &Connection, since_ms: u64) -> rusqlite::Result<Vec<Message>> {
    let mut query = db.prepare(MESSAGES)?;
    let rows = query.query_map([since_ms as i64], |row| {
        let data = json(row.get(4)?);
        let at = data["time"]["created"].as_u64().unwrap_or(row.get::<_, i64>(3)?.unsigned_abs());
        let copied = at < row.get::<_, i64>(8)?.unsigned_abs();
        let message = Message {
            session: row.get(0)?,
            id: row.get(1)?,
            kind: row.get(2)?,
            at,
            data,
            dir: PathBuf::from(row.get::<_, String>(5)?),
            model: json(row.get(6)?),
            child: row.get::<_, Option<String>>(7)?.is_some(),
        };
        Ok((!copied).then_some(message))
    })?;
    Ok(rows.filter_map(Result::ok).flatten().collect())
}

fn tool_parts(db: &Connection, since_ms: u64) -> rusqlite::Result<BTreeMap<String, Vec<Value>>> {
    let mut query = db.prepare(TOOLS)?;
    let rows = query.query_map([since_ms as i64], |row| Ok((row.get::<_, String>(0)?, json(row.get(1)?))))?;
    let mut out: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for (id, part) in rows.filter_map(Result::ok) {
        out.entry(id).or_default().push(part);
    }
    Ok(out)
}

fn tokens(message: &Message) -> Option<Rec> {
    let used = &message.data["tokens"];
    let model = message.data["model"]["id"].as_str().or(message.model["id"].as_str())?;
    let reasoning = count(&used["reasoning"]);
    let tokens = [
        count(&used["input"]),
        count(&used["cache"]["read"]),
        count(&used["cache"]["write"]),
        0,
        count(&used["output"]) + reasoning,
        reasoning,
    ];
    rec(None, message.at / 3_600_000, model, tokens)
}

fn add_skills(skills: &mut Loads, message: &Message, calls: &[Value]) {
    let mut add = |name: String| *skills.entry(name).or_default() += 1;
    if message.kind == "skill"
        && let Some(id) = message.data["skill"].as_str()
    {
        add(id.to_string());
    }
    let mut seen = HashSet::new();
    for call in calls.iter().filter(|c| c["type"] == "tool" && seen.insert(c["id"].as_str())) {
        let (input, state) = (&call["state"]["input"], &call["state"]);
        if call["name"] == "skill" {
            let dir = state["metadata"]["directory"].as_str().filter(|d| d.starts_with('/'));
            let key = dir.map(|d| skill_key(d, None, None)).or(input["id"].as_str().map(str::to_string));
            key.into_iter().for_each(&mut add);
        } else if call["name"] == "read" || call["name"] == "shell" {
            tool_reads(input, Some(&message.dir)).into_iter().for_each(&mut add);
        }
    }
}

#[cfg(test)]
mod tests;
