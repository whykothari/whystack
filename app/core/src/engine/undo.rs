use super::*;
use record::Entry;
use write::{parse, render};

fn write_text(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    crate::atomic::write(path, text, None).map_err(|e| format!("cannot write {}: {e}", short(path)))
}

fn same_hash(path: &Path, hash: &Option<String>) -> bool {
    record::hash_of(&fs::read_to_string(path).ok()) == *hash
}

pub fn revert(entry: &Entry, skipped: &mut Vec<String>) -> Result<(), String> {
    let path = &entry.path;
    let Some(data) = &entry.data else {
        skipped.push(format!("{} has no old copy", short(path)));
        return Ok(());
    };
    match entry.kind.as_str() {
        "keys" => {
            let Some(text) = fs::read_to_string(path).ok() else {
                skipped.push(format!("{} is gone", short(path)));
                return Ok(());
            };
            let Some(mut value) = parse(path, &text) else {
                skipped.push(format!("{} cannot be read", short(path)));
                return Ok(());
            };
            let mut changed = false;
            for key in data["keys"].as_array().into_iter().flatten() {
                let at = jsonpath::path_of(key);
                let now = jsonpath::get(&value, &at).cloned();
                let wrote = key["new_had"].as_bool().unwrap_or(false).then(|| key["new"].clone());
                if now != wrote {
                    skipped.push(format!("{} {} changed after the apply", short(path), at.join(".")));
                    continue;
                }
                if key["had"] == Value::Bool(true) {
                    jsonpath::set(&mut value, &at, key["old"].clone());
                } else {
                    jsonpath::del(&mut value, &at);
                }
                changed = true;
            }
            if changed {
                write_text(path, &render(path, &value))?;
            }
        }
        "made" => {
            if same_hash(path, &entry.new_hash) {
                fs::remove_file(path).map_err(|e| e.to_string())?;
            } else if path.exists() {
                skipped.push(format!("{} changed after the apply", short(path)));
            }
        }
        _ => {
            let old = data["old"].as_str().unwrap_or_default();
            if same_hash(path, &entry.new_hash) {
                write_text(path, old)?;
            } else {
                skipped.push(format!("{} changed after the apply", short(path)));
            }
        }
    }
    Ok(())
}

pub fn revert_all(db: &Connection, state: &Path, id: i64) -> Result<Vec<String>, String> {
    let key = record::key(state);
    let mut skipped = Vec::new();
    for entry in record::entries(db, id, key.as_ref())?.iter().rev() {
        revert(entry, &mut skipped)?;
    }
    Ok(skipped)
}

pub fn rollback_stale(db: &Connection, state: &Path) -> Result<Vec<String>, String> {
    let mut said = Vec::new();
    for id in record::pending(db)? {
        let skipped = revert_all(db, state, id)?;
        record::finish(db, id, record::ROLLED_BACK, Some("a crash left it pending"))?;
        said.push(format!("whystack rolled back an apply that a crash cut short ({} files left as they are)", skipped.len()));
    }
    Ok(said)
}

pub fn can_undo(db: &Connection, project: &str) -> Option<record::Row> {
    record::newest(db, project)
        .ok()
        .flatten()
        .filter(|r| r.state == record::DONE && record::has_copies(db, r.id))
}

pub fn undo(env: Env, project: &Path) -> Result<Vec<Line>, String> {
    let _lock = lock(&env.state)?;
    let db = crate::store::open_in(&env.state)?;
    let mut out: Vec<Line> = rollback_stale(&db, &env.state)?
        .into_iter()
        .map(Line::Say)
        .collect();
    let key = project.display().to_string();
    let row = can_undo(&db, &key).ok_or_else(|| format!("{} has no change to undo", short(project)))?;
    let skipped = revert_all(&db, &env.state, row.id)?;
    match row.before.as_ref().filter(|b| !b.is_null()) {
        Some(before) => owned::save(&db, &Owned::from_json(before))?,
        None if !key.is_empty() => owned::remove(&db, project)?,
        None => {}
    }
    record::finish(&db, row.id, record::UNDONE, None)?;
    record::drop_copies(&db, &key, None)?;
    for s in &skipped {
        out.push(Line::Say(format!("left as it is: {s}")));
    }
    out.push(Line::Say(format!(
        "undid the last change in {}. Start a new agent session there",
        if key.is_empty() { "this computer".to_string() } else { short(project) }
    )));
    Ok(out)
}
