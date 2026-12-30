use super::*;
use change_history::Entry;
use whystack_base::config_text::{parse, render};
use whystack_base::file_hash::hash_of;

pub(crate) fn write_text(path: &Path, text: &str, mode: Option<u32>) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("cannot make {}: {e}", short(parent)))?;
    }
    let mode = mode.filter(|_| !path.exists());
    whystack_base::safe_write::write(path, text, mode).map_err(|e| format!("cannot write {}: {e}", short(path)))
}

fn same_hash(path: &Path, hash: &Option<String>) -> bool {
    hash_of(&fs::read_to_string(path).ok()) == *hash
}

fn put_back(
    now: Option<&Value>,
    wrote: Option<&Value>,
    old: Option<&Value>,
    at: &[String],
    left: &mut Vec<Vec<String>>,
) -> Option<Option<Value>> {
    if now == wrote || now == old {
        return Some(old.cloned());
    }
    if now.is_none() && old == Some(&json!({})) {
        return None;
    }
    if json_paths::is_server(at) {
        left.push(at.to_vec());
        return None;
    }
    let (Some(Value::Object(now)), Some(Value::Object(wrote))) = (now, wrote) else {
        left.push(at.to_vec());
        return None;
    };
    let old_map = old.and_then(Value::as_object);
    let mut out = now.clone();
    let names = wrote.keys().chain(old_map.into_iter().flat_map(|m| m.keys()));
    let names: Vec<String> = names.cloned().collect::<std::collections::BTreeSet<_>>().into_iter().collect();
    for name in names {
        let mut here = at.to_vec();
        here.push(name.clone());
        let back = put_back(now.get(&name), wrote.get(&name), old_map.and_then(|m| m.get(&name)), &here, left);
        match back {
            Some(Some(v)) => {
                out.insert(name, v);
            }
            Some(None) => {
                out.shift_remove(&name);
            }
            None => {}
        }
    }
    if out.is_empty() && old.is_none() { Some(None) } else { Some(Some(Value::Object(out))) }
}

fn exact(entry: &Entry) -> bool {
    entry.data.as_ref().is_some_and(|d| d["exact"] == true) && same_hash(&entry.path, &entry.new_hash)
}

fn puts_plugins_back(entry: &Entry) -> bool {
    let keys = entry.data.as_ref().and_then(|d| d["keys"].as_array()).into_iter().flatten();
    exact(entry) && keys.into_iter().any(|k| k["path"][0] == "enabledPlugins")
}

const PLUGIN_KEYS: [&str; 2] = ["enabledPlugins", "plugins"];

pub fn revert(entry: &Entry, installed: bool, skipped: &mut Vec<String>) -> Result<(), String> {
    let path = &entry.path;
    if same_hash(path, &entry.old_hash) {
        return Ok(());
    }
    let Some(data) = &entry.data else {
        skipped.push(format!("{} has no old copy", short(path)));
        return Ok(());
    };
    match entry.kind.as_str() {
        "skill-list" => crate::device::adapters::skill_lists::revert(path, data, skipped),
        "keys" if exact(entry) => match data["old"].as_str() {
            Some(old) => write_text(path, old, None)?,
            None => fs::remove_file(path).map_err(|e| e.to_string())?,
        },
        "keys" => {
            let Some(text) = fs::read_to_string(path).ok() else {
                if data["made"] != Value::Bool(true) {
                    skipped.push(format!("{} is gone", short(path)));
                }
                return Ok(());
            };
            let Some(mut value) = parse(path, &text) else {
                skipped.push(format!("{} cannot be read", short(path)));
                return Ok(());
            };
            let before = value.clone();
            for key in data["keys"].as_array().into_iter().flatten() {
                let at = json_paths::path_of(key);
                let now = json_paths::get(&value, &at).cloned();
                let wrote = key["new_had"].as_bool().unwrap_or(false).then(|| key["new"].clone());
                let old = (key["had"] == Value::Bool(true)).then(|| key["old"].clone());
                let mut left = Vec::new();
                let wrote = if installed && at.first().is_some_and(|k| PLUGIN_KEYS.contains(&k.as_str())) {
                    now.clone()
                } else {
                    wrote
                };
                match put_back(now.as_ref(), wrote.as_ref(), old.as_ref(), &at, &mut left) {
                    Some(Some(back)) => json_paths::set(&mut value, &at, back),
                    Some(None) => json_paths::del(&mut value, &at),
                    None => {}
                }
                for at in left {
                    skipped.push(format!("{} {} changed after the apply", short(path), at.join(".")));
                }
            }
            let wrote_none = data["keys"].as_array().is_none_or(Vec::is_empty);
            if data["made"] == Value::Bool(true)
                && (value != before || wrote_none)
                && value.as_object().is_some_and(|m| m.is_empty())
            {
                fs::remove_file(path).map_err(|e| e.to_string())?;
            } else if value != before {
                write_text(path, &render(path, &value), None)?;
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
                let mode = data["mode"].as_u64().and_then(|m| u32::try_from(m).ok());
                write_text(path, old, mode)?;
            } else {
                skipped.push(format!("{} changed after the apply", short(path)));
            }
        }
    }
    Ok(())
}

pub fn revert_all(db: &Connection, state: &Path, id: i64, failed_run: bool) -> Result<Vec<String>, String> {
    let key = change_history::found_key(state);
    let mut skipped = Vec::new();
    let mut said = Vec::new();
    let undos = change_history::undos(db, id)?;
    for undo in undos.iter().rev() {
        if !failed_run && matches!(undo, run_acts::Undo::Plugin { .. } | run_acts::Undo::AfterFail(_)) {
            continue;
        }
        if let Err(e) = run_acts::run_undo(undo, state, &mut said) {
            skipped.push(format!("{}: {e}", undo.shown()));
        }
    }
    skipped.extend(said.into_iter().map(|line| match line {
        Line::Say(text) | Line::Raw(text) => text,
    }));
    let entries = change_history::entries(db, id, key.as_ref())?;
    let plugins_back = entries.iter().any(puts_plugins_back);
    let installed = undos.iter().any(|u| matches!(u, run_acts::Undo::Act(Act::Try { .. })));
    for entry in entries.iter().rev() {
        revert(entry, installed, &mut skipped)?;
    }
    for undo in undos.iter().filter(|_| !failed_run && !plugins_back) {
        if let run_acts::Undo::Plugin { id, scope, reinstall: false } = undo
            && let Err(e) = run_acts::run_act(&run_acts::plugin_run("disable", id, scope), state, &mut Vec::new())
        {
            skipped.push(format!("claude plugin disable {id}: {e}"));
        }
    }
    Ok(skipped)
}

pub fn rollback_stale(db: &Connection, state: &Path) -> Result<Vec<String>, String> {
    let mut said = Vec::new();
    for id in change_history::pending(db)? {
        let found = change_history::entries(db, id, change_history::found_key(state).as_ref())?;
        if found.iter().any(|e| e.lost || e.data.is_none()) {
            change_history::finish_crashed(db, id, Some("with no readable copy of some files"))?;
            said.push("whystack found an apply that a crash cut short. It has no readable copy of some of its files, so it changed no file. Check the files of that apply".to_string());
            continue;
        }
        let skipped = revert_all(db, state, id, true)?;
        change_history::finish_crashed(db, id, (!skipped.is_empty()).then_some("and some files stay as they are"))?;
        said.push(format!(
            "whystack rolled back an apply that a crash cut short ({} files left as they are)",
            skipped.len()
        ));
    }
    Ok(said)
}

pub fn can_undo(db: &Connection, project: &str) -> Option<change_history::Row> {
    change_history::newest(db, project)
        .ok()
        .flatten()
        .filter(|r| r.state == change_history::DONE && change_history::has_copies(db, r.id))
}

pub type Restore = fn(&Connection, &change_history::Row, &Path, Option<&[u8; 32]>) -> Result<(), String>;
pub type Owner = fn(&Connection, &Path) -> Option<String>;

pub fn undo(env: Env, project: &Path, restore: Restore, owner: Owner) -> Result<Vec<Line>, String> {
    let _lock = change_lock::lock(&env.state)?;
    let db = whystack_base::database::open_in(&env.state)?;
    let mut out: Vec<Line> = rollback_stale(&db, &env.state)?.into_iter().map(Line::Say).collect();
    let key = project.display().to_string();
    let row = can_undo(&db, &key).ok_or_else(|| format!("{} has no change to undo", short(project)))?;
    let old = row.before.as_ref().and_then(|b| b["id"].as_str().map(str::to_string)).or_else(|| owner(&db, project));
    if let Some(old) = old.as_deref()
        && !whystack_projects::git_worktrees::is_project(old, project)
    {
        change_history::drop_copies(&db, &key, None)?;
        return Err(format!(
            "{} is a new checkout at the path of the one that made the last change, so whystack does not undo it",
            short(project)
        ));
    }
    if change_history::entries(&db, row.id, change_history::found_key(&env.state).as_ref())?.iter().any(|e| e.lost) {
        change_history::drop_copies(&db, &key, None)?;
        return Err(format!(
            "cannot undo the last change of {}: the vault key changed, so its undo copy is gone. Run whystack mode none there to remove the mode",
            short(project)
        ));
    }
    let vault_key = change_history::found_key(&env.state);
    let (entries, undos) =
        (change_history::entries(&db, row.id, vault_key.as_ref())?, change_history::undos(&db, row.id)?);
    let since = row.before.as_ref().and_then(|b| b["since"].as_i64());
    let restored = row.table == device::HISTORY && row.before.as_ref().is_some_and(|b| b["modes"].is_array());
    let day_one = day_one::Watch::undo(&env, &db, vault_key, &entries, &undos, restored)?;
    let skipped = revert_all(&db, &env.state, row.id, false)?;
    let tx = db.unchecked_transaction().map_err(whystack_base::database::err)?;
    if row.table != crate::mode::HISTORY {
        day_one.save(&tx, vault_key.as_ref(), &undos, since.unwrap_or(change_history::now()))?;
    }
    restore(&tx, &row, project, vault_key.as_ref())?;
    change_history::finish(&tx, row.id, change_history::UNDONE, None)?;
    change_history::drop_copies(&tx, &key, None)?;
    tx.commit().map_err(whystack_base::database::err)?;
    for s in &skipped {
        out.push(Line::Say(format!("left as it is: {s}")));
    }
    out.push(Line::Say(format!(
        "undid the last change in {}. Start a new agent session there",
        if key.is_empty() { "this computer".to_string() } else { short(project) }
    )));
    Ok(out)
}
