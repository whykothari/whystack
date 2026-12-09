use super::*;

fn forget(ctx: &mut Ctx, row: &ProjectMode, note: Option<String>) -> Result<(), String> {
    for writer in adapters::all() {
        if let Err(e) = writer.forget(ctx, row) {
            if e != "forget" {
                ctx.say(format!("warning: whystack kept the mode record of the gone worktree {}: {e}", short(&row.dir)));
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

pub fn run(ctx: &mut Ctx, quiet: bool) -> Result<(), String> {
    ctx.project = "forget".to_string();
    for row in project_modes::all(&ctx.db)? {
        let row = row.open(|| change_history::found_key(&ctx.env.state)).unwrap_or(row);
        let Some(main) = row.worktree.clone() else {
            continue;
        };
        let dir = row.dir.clone();
        if !dir.is_absolute() {
            continue;
        }
        if git_worktrees::worktree_gone(&dir, &main) {
            let note = (!quiet).then(|| {
                format!(
                    "the worktree {} is gone, so whystack removed its mode record",
                    short(&dir)
                )
            });
            let _ = forget(ctx, &row, note);
            continue;
        }
        let Some(id) = dir.is_dir().then(|| git_worktrees::worktree_id(&dir)).flatten() else {
            continue;
        };
        match &row.id {
            None => {
                let mut row = row.clone();
                row.id = Some(id);
                ctx.set_owned(&dir, Some(row));
            }
            Some(old) if *old != id => {
                let note = (!quiet).then(|| {
                    format!(
                        "{} is a new worktree at the path of a gone one, so whystack removed the mode record of the old one",
                        short(&dir)
                    )
                });
                let _ = forget(ctx, &row, note);
            }
            _ => {}
        }
    }
    Ok(())
}

fn stale(r: &ProjectMode) -> bool {
    r.worktree.is_some()
        && (fs::symlink_metadata(&r.dir).is_err() || r.id.is_none() || r.id != git_worktrees::worktree_id(&r.dir))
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
        run(ctx, self.quiet).map(|_| (true, Vec::new()))
    }
}
