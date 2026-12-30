use super::adapters::skill_lists;
use super::*;
use crate::mode::{ModeAsk, forget_worktrees::Forget, project_modes};
use crate::utils::first_state::{Row, Was};
use rusqlite::OptionalExtension;
use whystack_base::{database, whystack_folders};

pub const KIND: &str = "restore";
const DONE: &str = "put this computer back as it was before whystack. Your stack stays, so you can come back";

#[derive(Clone, Debug, Default)]
pub struct Restore {
    pub modes: Modes,
}

impl Job for Restore {
    type State = DeviceState;

    fn kind(&self) -> &'static str {
        KIND
    }

    fn history(&self) -> &'static str {
        HISTORY
    }

    fn run(&self, ctx: &mut Ctx, _applying: bool) -> Result<(bool, Vec<String>), String> {
        ctx.domain.exact = true;
        ctx.domain.restored = Some(
            json!({ "since": day_one::since(&ctx.db)?, "late": !day_one::old_changes(&ctx.db)?.is_empty(), "modes": self.modes.iter().map(|(dir, id)| json!({ "dir": dir.display().to_string(), "id": id })).collect::<Vec<_>>() }),
        );
        for plugin in day_one::plugins(&ctx.db)? {
            ctx.act(Act::Try { program: plugin.program, args: plugin.off, back: Some(plugin.on) });
        }
        let key = change_history::found_key(&ctx.env.state);
        let rows = day_one::rows(&ctx.db, &ctx.env.state, key.as_ref())?;
        let done: Vec<PathBuf> = rows.iter().map(|r| r.path.clone()).collect();
        let mut folders: Vec<PathBuf> = rows.iter().flat_map(|r| r.folders.clone()).collect();
        for row in rows {
            put_row_back(ctx, row)?;
        }
        skill_lists::sync(ctx, None, false)?;
        link_stack::unlink(ctx, &done)?;
        folders.sort_by_key(|f| std::cmp::Reverse(f.components().count()));
        for folder in &folders {
            ctx.view.rmdir(folder);
        }
        for (dir, _) in &self.modes {
            for file in crate::mode::adapters::all().iter().filter_map(|w| w.settings()) {
                if let Some(folder) = Path::new(file.rel).parent().filter(|p| !p.as_os_str().is_empty()) {
                    ctx.view.rmdir(&dir.join(folder));
                }
            }
        }
        ctx.domain.links = Some(BTreeMap::new());
        ctx.say(DONE);
        Ok((true, Vec::new()))
    }
}

fn put_row_back(ctx: &mut Ctx, row: Row) -> Result<(), String> {
    let now = row.look();
    let back = row.back(&now);
    let path = row.path;
    match (&now, back) {
        (Was::Lost, _) => {
            return Err(format!("whystack cannot read {}. Make the file readable, then restore again", short(&path)));
        }
        (_, Was::Lost) => ctx.say(format!("{} has no old copy that whystack can read, so it stays", short(&path))),
        (now, back) if *now == back => {
            if *now != row.last && *now != row.base {
                ctx.say(format!("{} changed after whystack wrote it, so it stays", short(&path)));
            }
        }
        (Was::Link(_), Was::Absent) => drop(ctx.act(Act::Unlink { path })),
        (Was::Link(_) | Was::Absent, Was::Link(src)) => drop(ctx.act(Act::Link { src, dst: path })),
        (Was::Link(_) | Was::Absent, Was::Moved(from)) if fs::symlink_metadata(&from).is_ok() => {
            ctx.act(Act::Back { from, to: path });
        }
        (_, Was::Moved(from)) => ctx.say(format!("{} is gone, so {} stays", short(&from), short(&path))),
        (_, Was::Text(text, mode)) => {
            ctx.log_change(&path, "none", "put back as it was before whystack");
            ctx.view.write_mode(&path, &text, mode)?;
        }
        (Was::Text(..), Was::Absent) => {
            ctx.log_change(&path, "none", "removed, because it was not there before whystack");
            ctx.view.remove(&path)?;
        }
        _ => ctx.say(format!("{} stays", short(&path))),
    }
    Ok(())
}

pub struct Restored {
    pub said: Vec<Line>,
    stays: Vec<String>,
    pub error: Option<String>,
}

pub fn mode_folders(db: &Connection) -> Result<(Vec<PathBuf>, Vec<PathBuf>), String> {
    let mut rows: Vec<_> = project_modes::all(db)?.into_iter().filter(project_modes::ProjectMode::has_mode).collect();
    rows.sort_by_key(|row| row.worktree.is_none());
    Ok(rows.into_iter().map(|row| row.dir).partition(|dir| dir.is_dir()))
}

fn store() -> Result<PathBuf, String> {
    let kept = whystack_folders::home_dir_of("state")?;
    if whystack_folders::home_stack().is_none() && kept.join(database::FILE).is_file() {
        let stack = kept.with_file_name("stack");
        return Err(format!("cannot find your stack folder {}. Put it back, then try again", short(&stack)));
    }
    whystack_folders::state_dir()
}

fn last_change(state: &Path, dir: &Path) -> Result<Option<i64>, String> {
    Ok(undo_files::can_undo(&database::open_in(state)?, &dir.display().to_string()).map(|row| row.id))
}

type Modes = Vec<(PathBuf, Option<i64>)>;

fn put_all_back(state: &Path, done: &mut Restored, modes: &mut Modes) -> Result<(), String> {
    let mut run = |outcome: Outcome, why: String| {
        done.said.extend(outcome.out);
        if outcome.ok { Ok(()) } else { Err(why) }
    };
    let (projects, gone) = mode_folders(&database::open_in(state)?)?;
    for dir in projects {
        let ask = ModeAsk { name: Some("none".to_string()), dir: dir.clone(), ..Default::default() };
        let before = last_change(state, &dir)?;
        run(apply(&ask, None), format!("cannot take the mode out of {}", short(&dir)))?;
        let after = last_change(state, &dir)?;
        modes.push((dir, after.filter(|_| after != before)));
    }
    if !gone.is_empty() {
        let forget = Forget { quiet: false, strict: true };
        run(apply(&forget, None), "cannot remove the agent entries of the gone worktrees".to_string())?;
    }
    let outcome = apply(&Restore { modes: modes.clone() }, None);
    let stays = texts(&outcome.out).into_iter().filter(|line| line != DONE).collect();
    run(outcome, "cannot put the files of this computer back".to_string())?;
    done.stays = stays;
    Ok(())
}

pub fn everything() -> Result<Restored, String> {
    let state = store()?;
    let mut done = Restored { said: Vec::new(), stays: Vec::new(), error: None };
    let mut modes = Vec::new();
    if let Err(error) = put_all_back(&state, &mut done, &mut modes) {
        for (dir, _) in modes.iter().rev().filter(|(_, id)| id.is_some()) {
            done.said.extend(Env::load().and_then(|env| undo(env, dir)).unwrap_or_else(|e| vec![Line::Say(e)]));
        }
        done.error = Some(error);
    }
    Ok(done)
}

fn last_restore(db: &Connection) -> Result<Option<(i64, Value)>, String> {
    let Some(row) = undo_files::can_undo(db, "").filter(|row| row.table == HISTORY) else { return Ok(None) };
    let kind: Option<(String, i64)> = db
        .query_row("SELECT kind, finished FROM device_history WHERE id = ?1", [row.id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()
        .map_err(database::err)?;
    Ok(kind.filter(|(kind, _)| kind == KIND).map(|(_, at)| (at, row.before.unwrap_or_default())))
}

fn bring_back() -> Result<Restored, String> {
    let env = Env::load()?;
    let Some((_, before)) = last_restore(&database::open_in(&env.state)?)? else {
        return Err("whystack is on now, or something changed after the restore. Run whystack link".into());
    };
    let mut done = Restored { said: undo(env, Path::new(""))?, stays: Vec::new(), error: None };
    for mode in before["modes"].as_array().into_iter().flatten().rev() {
        let (Some(dir), Some(id)) = (mode["dir"].as_str().map(Path::new), mode["id"].as_i64()) else { continue };
        if last_change(&Env::load()?.state, dir)? != Some(id) {
            done.stays.push(format!("{} changed after the restore, so it keeps its new role", short(dir)));
            continue;
        }
        match undo(Env::load()?, dir) {
            Ok(lines) => done.said.extend(lines),
            Err(e) => done.stays.push(e),
        }
    }
    Ok(done)
}

pub fn undo_computer(env: Env) -> Result<Vec<Line>, String> {
    match last_restore(&database::open_in(&env.state)?)? {
        Some(_) => {
            bring_back().map(|done| done.said.into_iter().chain(done.stays.into_iter().map(Line::Say)).collect())
        }
        None => undo(env, Path::new("")),
    }
}

pub fn status_json() -> Result<String, String> {
    let state = store()?;
    let Some(db) = database::open_to_read(&state)? else { return Ok(json!({ "state": "none" }).to_string()) };
    if db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).map_err(database::err)? < 4 {
        return Ok(json!({ "state": "none" }).to_string());
    }
    if let Some((at, before)) = last_restore(&db)? {
        return Ok(
            json!({ "state": "restored", "at": at, "since": before["since"], "late": before["late"] }).to_string()
        );
    }
    let rows = day_one::rows(&db, &state, change_history::found_key(&state).as_ref())?;
    let (links, files): (Vec<_>, Vec<_>) = rows.iter().partition(|r| r.is_link());
    let in_skills = |r: &&&Row| r.path.parent().is_some_and(|p| p.ends_with("skills"));
    let names: std::collections::BTreeSet<_> =
        links.iter().filter(in_skills).filter_map(|r| r.path.file_name()).collect();
    let plugins = day_one::plugins(&db)?.iter().filter(|p| !p.off.iter().any(|w| w == "marketplace")).count();
    let projects = mode_folders(&db)?.0.len();
    let since = day_one::since(&db)?;
    let none = rows.is_empty() && plugins == 0 && projects == 0;
    Ok(json!({
        "state": if none { "none" } else { "ready" },
        "since": since,
        "late": !day_one::old_changes(&db)?.is_empty(),
        "skills": names.len(),
        "rules": links.iter().filter(|r| !in_skills(r)).count(),
        "settings": files.len(),
        "plugins": plugins,
        "projects": projects,
    })
    .to_string())
}

pub fn restore_json() -> Result<String, String> {
    let done = everything()?;
    match done.error {
        Some(e) => Err([texts(&done.said), vec![e]].concat().join(". ")),
        None => Ok(json!({ "ok": true, "stays": done.stays }).to_string()),
    }
}

pub fn back_json() -> Result<String, String> {
    bring_back().map(|done| json!({ "ok": true, "stays": done.stays }).to_string())
}
