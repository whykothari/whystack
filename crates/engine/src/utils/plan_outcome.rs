use super::*;
use staged_files::{Write, put, to_write_from};

pub trait DomainState: Default + Sized {
    fn check(_ctx: &Ctx<Self>, _notes: &mut Vec<Line>) -> Result<(), String> {
        Ok(())
    }

    fn sum_part(_ctx: &Ctx<Self>) -> String {
        String::new()
    }

    fn trust_dir(_ctx: &Ctx<Self>) -> Option<PathBuf> {
        None
    }

    fn last_write(_ctx: &Ctx<Self>) -> Option<PathBuf> {
        None
    }

    fn moved(_ctx: &Ctx<Self>, _writes: &[Write]) -> Option<String> {
        None
    }

    fn before(_ctx: &Ctx<Self>) -> Option<Value> {
        None
    }

    fn save(_ctx: &Ctx<Self>, _tx: &Connection, _vault_key: Option<&[u8; 32]>) -> Result<(), String> {
        Ok(())
    }
}

impl DomainState for () {}

pub trait Job {
    type State: DomainState;

    fn kind(&self) -> &'static str;

    fn history(&self) -> &'static str;

    fn run(&self, ctx: &mut Ctx<Self::State>, applying: bool) -> Result<(bool, Vec<String>), String>;
}

pub struct Plan {
    pub out: Vec<Line>,
    pub changes: Vec<staged_files::Change>,
    pub kept: Vec<staged_files::Change>,
    pub acts: Vec<Act>,
    pub sum: String,
    pub approvals: Vec<String>,
    pub trust: Option<PathBuf>,
    pub project: String,
    pub error: Option<String>,
    pub ok: bool,
}

pub struct Outcome {
    pub out: Vec<Line>,
    pub ok: bool,
    pub stale: bool,
}

pub fn sum_of<X: DomainState>(ctx: &Ctx<X>, changes: &[staged_files::Change]) -> String {
    let mut all = String::new();
    for c in changes {
        all.push_str(&format!("{}\0{}\0", c.real.display(), c.new.as_deref().unwrap_or("\u{1}gone")));
    }
    for a in &ctx.acts {
        all.push_str(&a.to_json().to_string());
    }
    all.push_str(&X::sum_part(ctx));
    whystack_base::file_hash::sha256(all.as_bytes())
}

pub fn lines(out: &[Line]) -> String {
    out.iter()
        .map(|l| match l {
            Line::Say(t) => format!("whystack: {t}"),
            Line::Raw(t) => t.clone(),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn summary(plan: &Plan) -> Vec<String> {
    let place = if plan.project.is_empty() { "this computer".to_string() } else { short(Path::new(&plan.project)) };
    let mut out = vec![format!("plan for {place}:")];
    out.extend(plan.approvals.iter().map(|f| format!("  approve  {f}")));
    for c in &plan.changes {
        let verb = match (&c.orig, &c.new) {
            (None, _) => "make",
            (_, None) => "delete",
            _ => "write",
        };
        out.push(format!("  {verb:<7}  {}", short(&c.real)));
    }
    out.extend(plan.acts.iter().map(|a| format!("  {}", a.shown())));
    if let Some(dir) = &plan.trust {
        out.push(format!("  trust    {} in Codex", short(dir)));
    }
    out.push(format!("  sum      {}", &plan.sum[..12.min(plan.sum.len())]));
    out
}

pub fn plan<J: Job>(job: &J, applying: bool) -> Result<Plan, String> {
    let env = Env::load()?;
    let mut ctx = Ctx::<J::State>::new(env, job.kind(), true)?;
    ctx.dry = !applying;
    Ok(finish_plan(&mut ctx, job, applying))
}

fn finish_plan<J: Job>(ctx: &mut Ctx<J::State>, job: &J, applying: bool) -> Plan {
    let result = job.run(ctx, applying);
    let (changes, kept): (Vec<_>, Vec<_>) = ctx.view.changes().into_iter().partition(|c| c.new != c.orig);
    let sum = sum_of(ctx, &changes);
    let (ok, approvals, error) = match result {
        Ok((ok, a)) => (ok, a, None),
        Err(e) => (false, Vec::new(), Some(e)),
    };
    Plan {
        out: ctx.out.clone(),
        acts: ctx.acts.clone(),
        sum,
        approvals,
        trust: J::State::trust_dir(ctx),
        project: ctx.project.clone(),
        changes,
        kept,
        error,
        ok,
    }
}

pub fn apply<J: Job>(job: &J, want: Option<&str>) -> Outcome {
    match Env::load() {
        Ok(env) => apply_with(env, job, want),
        Err(e) => Outcome { out: vec![Line::Say(e)], ok: false, stale: false },
    }
}

pub fn apply_with<J: Job>(env: Env, job: &J, want: Option<&str>) -> Outcome {
    let mut out = Vec::new();
    match apply_inner(env, job, want, &mut out) {
        Ok((ok, stale)) => Outcome { out, ok, stale },
        Err(e) => {
            out.push(Line::Say(e));
            Outcome { out, ok: false, stale: false }
        }
    }
}

fn apply_inner<J: Job>(env: Env, job: &J, want: Option<&str>, out: &mut Vec<Line>) -> Result<(bool, bool), String> {
    let state = env.state.clone();
    let _lock = change_lock::lock(&state)?;
    let mut ctx = Ctx::<J::State>::new(env, job.kind(), false)?;
    ctx.dry = false;
    out.extend(undo_files::rollback_stale(&ctx.db, &state)?.into_iter().map(Line::Say));
    let plan = finish_plan(&mut ctx, job, true);
    let mut notes = Vec::new();
    if plan.error.is_none() {
        J::State::check(&ctx, &mut notes)?;
    }
    out.extend(plan.out.iter().cloned());
    out.extend(notes);
    if let Some(e) = plan.error {
        return Err(e);
    }
    if want.is_some_and(|w| w != plan.sum) {
        return Ok((false, true));
    }
    let before: Vec<Option<String>> = plan.changes.iter().chain(&plan.kept).map(|c| fs::read_to_string(&c.real).ok()).collect();
    let mut said = Vec::new();
    for act in &plan.acts {
        if let Err(e) = run_acts::run_act(act, &state, &mut said) {
            out.extend(said);
            return Err(format!("{e}, so whystack stopped before it wrote the planned files. Run again to finish"));
        }
    }
    out.extend(said);
    let mut writes: Vec<Write> = plan
        .changes
        .iter()
        .chain(&plan.kept)
        .zip(before)
        .map(|(c, b)| to_write_from(c, Some(b)))
        .collect::<Result<_, _>>()?;
    let last = J::State::last_write(&ctx);
    writes.sort_by_key(|w| Some(&w.path) == last.as_ref());
    let project = ctx.project.clone();
    let before = J::State::before(&ctx);
    let id = if writes.is_empty() && plan.acts.is_empty() {
        None
    } else {
        let key = change_history::key(&state);
        let tx = ctx.db.unchecked_transaction().map_err(whystack_base::database::err)?;
        let id = change_history::begin(&tx, job.history(), &project, &ctx.kind, ctx.mode.as_deref(), &plan.acts, before)?;
        for w in &writes {
            change_history::add(&tx, id, &w.entry, key.as_ref())?;
        }
        tx.commit().map_err(whystack_base::database::err)?;
        Some(id)
    };
    for (n, w) in writes.iter().enumerate() {
        let moved = (Some(&w.path) == last.as_ref()).then(|| J::State::moved(&ctx, &writes)).flatten();
        let done = match moved {
            Some(e) => Err(e),
            None => put(w),
        };
        if let Err(e) = done {
            let mut skipped = Vec::new();
            for back in writes[..n].iter().rev() {
                let _ = undo_files::revert(&back.entry, &mut skipped);
            }
            if let Some(id) = id {
                change_history::finish(&ctx.db, id, change_history::ROLLED_BACK, Some(&e))?;
            }
            return Err(e);
        }
    }
    for dir in &ctx.view.rmdirs {
        let _ = fs::remove_dir(dir);
    }
    let vault_key = change_history::key(&state);
    let tx = ctx.db.unchecked_transaction().map_err(whystack_base::database::err)?;
    if let Some(id) = id {
        change_history::finish(&tx, id, change_history::DONE, None)?;
        change_history::drop_copies(&tx, &project, Some(id))?;
    }
    J::State::save(&ctx, &tx, vault_key.as_ref())?;
    tx.commit().map_err(whystack_base::database::err)?;
    for (path, text) in &ctx.state_files {
        match text {
            Some(t) => {
                if let Some(parent) = path.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                let _ = fs::write(path, t);
            }
            None => {
                let _ = fs::remove_file(path);
            }
        }
    }
    change_history::changelog(&state, &ctx.log);
    Ok((plan.ok, false))
}

