use super::*;

fn forget(ctx: &mut Ctx, row: &ProjectMode, note: Option<String>) -> Result<(), String> {
    for writer in adapters::all() {
        if let Err(e) = writer.forget(ctx, row) {
            if e != "forget" {
                ctx.say(format!("warning: whystack kept the mode record of {}: {e}", short(&row.dir)));
            }
            return Err(e);
        }
    }
    ctx.set_owned(&row.dir, None);
    if let Some(note) = note {
        ctx.say(note);
    }
    Ok(())
}

pub fn run(ctx: &mut Ctx, quiet: bool, strict: bool) -> Result<(), String> {
    ctx.project = "forget".to_string();
    let mut failed = false;
    for row in project_modes::all(&ctx.db)? {
        let row = row.open(|| change_history::found_key(&ctx.env.state)).unwrap_or(row);
        let dir = row.dir.clone();
        if !dir.is_absolute() {
            continue;
        }
        if strict && fs::symlink_metadata(&dir).is_err() {
            let note = (!quiet).then(|| format!("{} is gone, so whystack removed its mode record", short(&dir)));
            failed |= forget(ctx, &row, note).is_err();
            continue;
        }
        if let Some(main) = &row.worktree
            && git_worktrees::worktree_gone(&dir, main)
        {
            let note =
                (!quiet).then(|| format!("the worktree {} is gone, so whystack removed its mode record", short(&dir)));
            failed |= forget(ctx, &row, note).is_err();
            continue;
        }
        let Some(id) = dir.is_dir().then(|| git_worktrees::project_id(&dir)).flatten() else {
            continue;
        };
        match &row.id {
            None => {
                let mut row = row.clone();
                row.id = Some(id);
                ctx.set_owned(&dir, Some(row));
            }
            Some(old) if *old != id && git_worktrees::is_project(old, &dir) => {
                let mut row = row.clone();
                row.id = Some(id);
                ctx.set_owned(&dir, Some(row));
            }
            Some(old) if *old != id => {
                let kind = if row.worktree.is_some() { "worktree" } else { "project" };
                let note = (!quiet).then(|| {
                    format!(
                        "{} is a new {kind} at the path of a gone one, so whystack removed the mode record of the old one",
                        short(&dir)
                    )
                });
                failed |= forget(ctx, &row, note).is_err();
            }
            _ => {}
        }
    }
    if strict && failed {
        return Err("whystack could not remove the agent entries of some gone worktrees".into());
    }
    Ok(())
}

fn stale(r: &ProjectMode) -> bool {
    if r.worktree.is_some() {
        return fs::symlink_metadata(&r.dir).is_err() || r.id.is_none() || r.id != git_worktrees::project_id(&r.dir);
    }
    r.dir.is_dir() && r.id.as_deref().is_some_and(|id| !git_worktrees::is_project(id, &r.dir))
}

pub fn any_gone(db: &Connection) -> bool {
    project_modes::all(db).is_ok_and(|rows| rows.iter().any(stale))
}

pub fn gone_at(db: &Connection, dir: &Path) -> bool {
    project_modes::all(db).is_ok_and(|rows| rows.iter().any(|r| dir.starts_with(&r.dir) && stale(r)))
}

#[derive(Clone, Debug)]
pub struct Forget {
    pub quiet: bool,
    pub strict: bool,
}

impl Job for Forget {
    type State = ModeState;

    fn kind(&self) -> &'static str {
        "forget"
    }

    fn history(&self) -> &'static str {
        HISTORY
    }

    fn run(&self, ctx: &mut Ctx, _applying: bool) -> Result<(bool, Vec<String>), String> {
        run(ctx, self.quiet, self.strict).map(|_| (true, Vec::new()))
    }
}
