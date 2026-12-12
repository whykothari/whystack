use super::*;
use staged_files::Write;

pub struct Trust {
    pub agent: &'static str,
    pub config: PathBuf,
    pub dir: PathBuf,
    pub files: Vec<(PathBuf, Option<String>)>,
    pub listed: fn(&Path) -> Vec<String>,
}

#[derive(Default)]
pub struct ModeState {
    pub owned: BTreeMap<PathBuf, Option<ProjectMode>>,
    pub trust: Option<Trust>,
    pub asked: String,
}

impl Ctx {
    pub fn owned(&self, dir: &Path) -> Result<Option<ProjectMode>, String> {
        match self.domain.owned.get(dir) {
            Some(found) => Ok(found.clone()),
            None => project_modes::load(&self.db, dir)?
                .map(|row| row.open(|| change_history::found_key(&self.env.state)))
                .transpose(),
        }
    }

    pub fn set_owned(&mut self, dir: &Path, row: Option<ProjectMode>) {
        self.domain.owned.insert(dir.to_path_buf(), row);
    }
}

impl DomainState for ModeState {
    fn check(ctx: &Ctx, notes: &mut Vec<Line>) -> Result<(), String> {
        if change_history::key(&ctx.env.state).is_some() {
            return Ok(());
        }
        let rows: Vec<&ProjectMode> = ctx.domain.owned.values().flatten().collect();
        if let Some((o, at)) = rows.iter().find_map(|o| o.secret_old().map(|at| (o, at))) {
            return Err(format!(
                "no vault key from the Keychain or secret-tool, and the old settings of {} hold a secret: {at}. Nothing changed. Allow whystack in the Keychain, or install secret-tool on Linux, then run the command again",
                short(&o.dir)
            ));
        }
        for o in rows.into_iter().filter(|o| o.plain_old()) {
            notes.push(Line::Say(format!("no vault key from the Keychain or secret-tool, so whystack saves the old settings of {} with no seal. They hold no secret", short(&o.dir))));
        }
        Ok(())
    }

    fn sum_part(ctx: &Ctx) -> String {
        let mut all = ctx.domain.asked.clone();
        all += &ctx
            .domain
            .owned
            .iter()
            .filter_map(|(dir, row)| Some(format!("approved {}={}", dir.display(), row.as_ref()?.approved.as_deref()?)))
            .collect::<String>();
        let Some(t) = &ctx.domain.trust else {
            return all;
        };
        all.push_str(&format!("trust {}", t.dir.display()));
        for (p, s) in &t.files {
            all.push_str(&format!("{}={}", p.display(), s.as_deref().unwrap_or("")));
        }
        all
    }

    fn trust_dir(ctx: &Ctx) -> Option<PathBuf> {
        ctx.domain.trust.as_ref().map(|t| t.dir.clone())
    }

    fn last_write(ctx: &Ctx) -> Option<PathBuf> {
        ctx.domain.trust.as_ref().map(|t| t.config.clone())
    }

    fn moved(ctx: &Ctx, writes: &[Write]) -> Option<String> {
        let t = ctx.domain.trust.as_ref()?;
        let changed = t
            .files
            .iter()
            .find(|(p, s)| fs::read(p).ok().map(|b| whystack_base::file_hash::sha256(&b)) != *s)
            .map(|(p, _)| p.clone());
        let added = (t.listed)(&t.dir)
            .into_iter()
            .map(|f| t.dir.join(f))
            .find(|p| !t.files.iter().any(|(q, _)| q == p) && !writes.iter().any(|w| w.path == *p));
        changed.or(added).map(|p| {
            format!(
                "{} changed during the apply, so whystack trusted nothing in {} and rolled back. Run again",
                short(&p),
                t.agent
            )
        })
    }

    fn before(ctx: &Ctx) -> Option<Value> {
        if ctx.project.is_empty() {
            return None;
        }
        let dir = Path::new(&ctx.project);
        let id = git_worktrees::project_id(dir);
        Some(match project_modes::load(&ctx.db, dir).ok().flatten() {
            Some(mut row) => {
                row.id = row.id.or(id);
                row.to_json()
            }
            None => json!({ "absent": true, "id": id }),
        })
    }

    fn save(ctx: &Ctx, tx: &Connection, vault_key: Option<&[u8; 32]>) -> Result<(), String> {
        for (dir, row) in &ctx.domain.owned {
            match row {
                Some(row) => project_modes::save(tx, row, vault_key)?,
                None => {
                    project_modes::remove(tx, dir)?;
                    if ctx.kind == "forget" {
                        change_history::drop_copies(tx, &dir.display().to_string(), None)?;
                    }
                }
            }
        }
        Ok(())
    }
}

pub fn restore_before(
    tx: &Connection,
    row: &change_history::Row,
    project: &Path,
    vault_key: Option<&[u8; 32]>,
) -> Result<(), String> {
    if row.table != HISTORY {
        return Ok(());
    }
    match row.before.as_ref().filter(|b| !b.is_null() && b["absent"] != true) {
        Some(before) => project_modes::save(tx, &ProjectMode::from_json(before), vault_key),
        None if !project.as_os_str().is_empty() => project_modes::remove(tx, project),
        None => Ok(()),
    }
}
