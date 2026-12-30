use super::first_state::{Row, Was, look_file, look_link};
use super::*;
use run_acts::Undo;
use rusqlite::params;
use whystack_base::database;

#[derive(Clone, Debug, PartialEq)]
pub struct Plugin {
    pub name: String,
    pub program: String,
    pub on: Vec<String>,
    pub off: Vec<String>,
}

pub fn plugin_of(program: &str, args: &[String]) -> Option<(Plugin, bool)> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let own = |w: &[&str]| w.iter().map(|w| w.to_string()).collect::<Vec<_>>();
    let short_name = Path::new(program).file_name()?.to_string_lossy().into_owned();
    let made = |name: String, other: Vec<String>, adds: bool| {
        let (on, off) = if adds { (args.to_vec(), other) } else { (other, args.to_vec()) };
        Some((Plugin { name: format!("{short_name} {name}"), program: program.into(), on, off }, adds))
    };
    match words.as_slice() {
        ["plugin", "marketplace", "add", from] => {
            let file = Path::new(from).join(crate::registries::MARKETPLACES[0]);
            let listed = whystack_stack::stack_files::read_json(&file).ok();
            let name = match listed.as_ref().and_then(|v| v["name"].as_str()) {
                Some(name) => name.to_string(),
                None if Path::new(from).is_absolute() => return None,
                None => from.split_once('/').filter(|(_, repo)| !repo.contains(['/', ':']))?.1.to_string(),
            };
            made(format!("marketplace {name}"), own(&["plugin", "marketplace", "remove", &name]), true)
        }
        ["plugin", "marketplace", "remove", name] => made(format!("marketplace {name}"), Vec::new(), false),
        ["plugin", "install", from, rest @ ..] => {
            let folder = Path::new(from).file_name().filter(|_| Path::new(from).is_dir());
            let id = folder.map_or(from.to_string(), |name| name.to_string_lossy().into_owned());
            made(format!("plugin {id}"), [own(&["plugin", "uninstall", &id]), own(rest)].concat(), true)
        }
        ["plugin", "add", id] => made(format!("plugin {id}"), own(&["plugin", "remove", id]), true),
        ["plugin", "uninstall" | "remove", id, ..] => made(format!("plugin {id}"), Vec::new(), false),
        _ => None,
    }
}

pub fn note_plugin(agent: &str, args: &[&str]) -> Result<(), String> {
    let program = whystack_providers::agents::bin_of(agent).unwrap_or(agent.into()).display().to_string();
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    let Some(found) = plugin_of(&program, &args) else { return Ok(()) };
    let db = database::open()?;
    let watch = Watch { seen: Vec::new(), plugins: vec![found], creates: true, rows: Vec::new() };
    watch.save(&db, None, &[], change_history::now())
}

pub fn around<T>(files: &[PathBuf], write: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    let Ok(env) = Env::load() else { return write() };
    let db = database::open_in(&env.state)?;
    let key = change_history::key(&env.state);
    let watch = Watch::new(&env, &db, key, files.iter(), &[], true)?;
    let out = write()?;
    watch.save(&db, key.as_ref(), &[], change_history::now())?;
    Ok(out)
}

struct Seen {
    path: PathBuf,
    link: bool,
    was: Was,
    folders: Vec<PathBuf>,
}

pub struct Watch {
    seen: Vec<Seen>,
    plugins: Vec<(Plugin, bool)>,
    creates: bool,
    rows: Vec<Row>,
}

pub fn watch<X>(ctx: &Ctx<X>, history: &str, plan: &Plan) -> Result<Option<Watch>, String> {
    if history == mode::HISTORY || (!ctx.project.is_empty() && ctx.kind != "edit") {
        return Ok(None);
    }
    let files = plan.changes.iter().chain(&plan.kept).map(|c| &c.real);
    let key = change_history::found_key(&ctx.env.state);
    Watch::new(&ctx.env, &ctx.db, key, files, &plan.acts, ctx.kind != device::restore::KIND).map(Some)
}

fn acts_in(undo: &Undo) -> Option<Act> {
    match undo {
        Undo::Act(act) => Some(act.clone()),
        Undo::IfLink { path, .. } | Undo::Put { to: path, .. } | Undo::Hide { path, .. } => {
            Some(Act::Unlink { path: path.clone() })
        }
        _ => None,
    }
}

impl Watch {
    fn new<'a>(
        env: &Env,
        db: &Connection,
        key: Option<[u8; 32]>,
        files: impl Iterator<Item = &'a PathBuf>,
        acts: &[Act],
        creates: bool,
    ) -> Result<Watch, String> {
        let mut skip = vec![env.state.clone(), env.repo().to_path_buf(), env.home.join(".local/bin")];
        skip.extend(whystack_stack::find_stack::whystack_home());
        let rows = rows(db, &env.state, key.as_ref())?;
        let mut watch = Watch { seen: Vec::new(), plugins: Vec::new(), creates, rows };
        for act in acts {
            match act {
                Act::Link { dst: path, .. } | Act::Unlink { path } | Act::Back { to: path, .. } => {
                    watch.see(path, true, &skip)
                }
                Act::Run { program, args, .. } | Act::Try { program, args, .. } => {
                    watch.plugins.extend(plugin_of(program, args))
                }
            }
        }
        for path in files {
            watch.see(path, false, &skip);
        }
        if !watch.plugins.is_empty() {
            for agent in device::adapters::all() {
                watch.see(&agent.settings(&env.home), false, &skip);
            }
        }
        Ok(watch)
    }

    pub fn undo(
        env: &Env,
        db: &Connection,
        key: Option<[u8; 32]>,
        entries: &[change_history::Entry],
        undos: &[Undo],
        creates: bool,
    ) -> Result<Watch, String> {
        let acts: Vec<Act> = undos.iter().filter_map(acts_in).collect();
        Watch::new(env, db, key, entries.iter().map(|e| &e.path), &acts, creates)
    }

    fn see(&mut self, path: &Path, link: bool, skip: &[PathBuf]) {
        if self.seen.iter().any(|s| s.path == path) || skip.iter().any(|s| path.starts_with(s)) {
            return;
        }
        let folders = path.ancestors().skip(1).take_while(|p| fs::symlink_metadata(p).is_err());
        self.seen.push(Seen {
            path: path.to_path_buf(),
            link,
            was: if link { look_link(path) } else { look_file(path) },
            folders: folders.map(Path::to_path_buf).collect(),
        });
    }

    pub fn save(self, db: &Connection, key: Option<&[u8; 32]>, undos: &[Undo], made: i64) -> Result<(), String> {
        for seen in &self.seen {
            let now = if seen.link { look_link(&seen.path) } else { look_file(&seen.path) };
            let mut was = seen.was.clone();
            if was == Was::Own
                && let Some((backup, _)) = undos.iter().filter_map(moved).find(|(_, path)| *path == seen.path)
            {
                was = Was::Moved(backup);
            }
            let (base, folders) = match self.rows.iter().find(|r| r.path == seen.path) {
                Some(_) if now == Was::Lost => continue,
                Some(row) if was == Was::Lost => (row.base.clone(), row.folders.clone()),
                Some(row) => (row.back(&was), row.folders.clone()),
                None if !self.creates || was == now => continue,
                None => (was, seen.folders.clone()),
            };
            let put_back = matches!(&base, Was::Moved(at) if now == Was::Own && fs::symlink_metadata(at).is_err());
            let path = seen.path.to_string_lossy();
            if base == now || put_back {
                db.execute("DELETE FROM day_one WHERE path = ?1", params![path]).map_err(database::err)?;
                continue;
            }
            let (base, last) = (base.to_json(&seen.path, key)?, now.to_json(&seen.path, key)?);
            store(db, &path, &base, &last, &folders, made)?;
        }
        self.save_plugins(db, made)
    }

    fn own_market(&self, have: &[Plugin], plugin: &str) -> bool {
        let Some((agent, id)) = plugin.split_once(" plugin ") else { return false };
        let Some((_, market)) = id.split_once('@') else { return false };
        let name = format!("{agent} marketplace {market}");
        have.iter().any(|p| p.name == name) || self.plugins.iter().any(|(p, adds)| *adds && p.name == name)
    }

    fn save_plugins(&self, db: &Connection, made: i64) -> Result<(), String> {
        let have = plugins(db)?;
        let mut taken_out = Vec::new();
        for (plugin, adds) in &self.plugins {
            let known = have.iter().any(|p| p.name == plugin.name);
            if !adds {
                if !known && !self.own_market(&have, &plugin.name) {
                    taken_out.push(&plugin.name);
                }
                db.execute("DELETE FROM day_one WHERE path = ?1", params![plugin.name]).map_err(database::err)?;
            } else if self.creates && !taken_out.contains(&&plugin.name) {
                let base = json!({ "program": plugin.program, "on": plugin.on, "off": plugin.off });
                store(db, &plugin.name, &base, &json!({}), &[], made)?;
            }
        }
        Ok(())
    }
}

fn moved(undo: &Undo) -> Option<(PathBuf, PathBuf)> {
    match undo {
        Undo::IfLink { then, .. } => moved(then),
        Undo::Put { from, to: path } | Undo::Hide { path, backup: from, .. } => Some((from.clone(), path.clone())),
        _ => None,
    }
}

fn store(
    db: &Connection,
    path: &str,
    base: &Value,
    last: &Value,
    folders: &[PathBuf],
    made: i64,
) -> Result<(), String> {
    let folders = json!(folders.iter().map(|f| f.display().to_string()).collect::<Vec<_>>());
    db.execute(
        "INSERT INTO day_one (path, base, last, folders, made) VALUES (?1, jsonb(?2), jsonb(?3), jsonb(?4), ?5)
         ON CONFLICT (path) DO UPDATE SET base = excluded.base, last = excluded.last",
        params![path, base.to_string(), last.to_string(), folders.to_string(), made],
    )
    .map_err(database::err)?;
    Ok(())
}

fn stored(db: &Connection) -> Result<Vec<(String, Value, Value, Value)>, String> {
    let mut query = db
        .prepare("SELECT path, json(base), json(last), json(folders) FROM day_one ORDER BY path")
        .map_err(database::err)?;
    let rows = query
        .query_map([], |r| {
            let value = |n: usize| r.get::<_, String>(n).map(|t| serde_json::from_str(&t).unwrap_or(Value::Null));
            Ok((r.get(0)?, value(1)?, value(2)?, value(3)?))
        })
        .map_err(database::err)?;
    rows.collect::<Result<_, _>>().map_err(database::err)
}

fn first_backup(state: &Path, path: &Path) -> Option<PathBuf> {
    let home = whystack_stack::find_stack::home()?;
    let rel = path.strip_prefix(&home).ok()?;
    let mut stamps: Vec<PathBuf> =
        fs::read_dir(state.join("backup")).ok()?.flatten().map(|e| e.path().join(rel)).collect();
    stamps.sort();
    stamps.into_iter().find(|p| fs::symlink_metadata(p).is_ok())
}

pub fn rows(db: &Connection, state: &Path, key: Option<&[u8; 32]>) -> Result<Vec<Row>, String> {
    let mut out: Vec<Row> = stored(db)?
        .into_iter()
        .filter(|(_, base, ..)| !base["program"].is_string())
        .map(|(path, base, last, folders)| Row {
            path: path.into(),
            base: Was::from_json(&base, key),
            last: Was::from_json(&last, key),
            folders: folders.as_array().into_iter().flatten().filter_map(|f| f.as_str().map(PathBuf::from)).collect(),
        })
        .collect();
    let mut first: Vec<(PathBuf, Was)> = Vec::new();
    for id in old_changes(db)? {
        for (path, was) in change_history::undos(db, id)?.iter().filter_map(was_before) {
            if !first.iter().any(|(p, _)| *p == path) && !out.iter().any(|r| r.path == path) {
                first.push((path, was));
            }
        }
    }
    for (path, target) in device::device_state::owned_links(db)? {
        if !out.iter().any(|r| r.path == path) {
            let known = first.iter().position(|(p, _)| *p == path).map(|at| first.remove(at).1);
            let base = known.or_else(|| first_backup(state, &path).map(Was::Moved)).unwrap_or(Was::Absent);
            out.push(Row { path, base, last: Was::Link(target), folders: Vec::new() });
        }
    }
    let kept = first.into_iter().filter(|(_, was)| matches!(was, Was::Moved(at) if fs::symlink_metadata(at).is_ok()));
    out.extend(kept.map(|(path, base)| Row { path, base, last: Was::Absent, folders: Vec::new() }));
    Ok(out)
}

fn was_before(undo: &Undo) -> Option<(PathBuf, Was)> {
    let Undo::IfLink { path, now: Some(_), then } = undo else { return None };
    let was = match &**then {
        Undo::Put { from, .. } => Was::Moved(from.clone()),
        Undo::Act(Act::Link { src, .. }) => Was::Link(src.clone()),
        _ => Was::Absent,
    };
    Some((path.clone(), was))
}

pub fn plugins(db: &Connection) -> Result<Vec<Plugin>, String> {
    let list = |v: &Value| v.as_array().into_iter().flatten().filter_map(|w| w.as_str().map(str::to_string)).collect();
    let mut out: Vec<Plugin> = stored(db)?
        .into_iter()
        .filter_map(|(name, base, ..)| {
            Some(Plugin {
                name,
                program: base["program"].as_str()?.into(),
                on: list(&base["on"]),
                off: list(&base["off"]),
            })
        })
        .collect();
    for id in old_changes(db)? {
        for act in change_history::acts(db, id)? {
            let (Act::Run { program, args, .. } | Act::Try { program, args, .. }) = &act else { continue };
            let Some((plugin, adds)) = plugin_of(program, args) else { continue };
            match (adds, out.iter().position(|p| p.name == plugin.name)) {
                (true, None) => out.push(plugin),
                (false, Some(at)) => drop(out.remove(at)),
                _ => {}
            }
        }
    }
    out.sort_by_key(|p| p.off.iter().any(|w| w == "marketplace"));
    Ok(out)
}

pub fn since(db: &Connection) -> Result<Option<i64>, String> {
    db.query_row("SELECT min(made) FROM day_one", [], |r| r.get(0)).map_err(database::err)
}

pub fn old_changes(db: &Connection) -> Result<Vec<i64>, String> {
    let mut query = db
        .prepare(
            "SELECT id FROM device_history WHERE state = 'done' AND started < ?1 AND id >
             (SELECT coalesce(max(id), 0) FROM device_history WHERE state = 'done' AND kind = 'restore') ORDER BY id",
        )
        .map_err(database::err)?;
    let rows = query.query_map(params![since(db)?.unwrap_or(i64::MAX)], |r| r.get(0)).map_err(database::err)?;
    rows.collect::<Result<_, _>>().map_err(database::err)
}
