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

    fn prepare_write(_ctx: &Ctx<Self>, _change: &staged_files::Change, _write: &mut Write) -> Result<(), String> {
        Ok(())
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

    fn settles(&self) -> bool {
        false
    }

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
    let mut all = changes_text(changes);
    for a in &ctx.acts {
        all.push_str(&a.to_json().to_string());
    }
    all.push_str(&X::sum_part(ctx));
    whystack_base::file_hash::sha256(all.as_bytes())
}

pub fn changes_text(changes: &[staged_files::Change]) -> String {
    changes.iter().map(|c| format!("{}\0{}", c.real.display(), change_text(c))).collect()
}

fn change_text(c: &staged_files::Change) -> String {
    let parse = |text: Option<&str>| match text {
        None => Some(Value::Object(Default::default())),
        Some(t) => config_text::parse(&c.real, t),
    };
    let (Some(new), Some(was), Some(will)) = (c.new.as_deref(), parse(c.orig.as_deref()), parse(c.new.as_deref()))
    else {
        return format!("{}\0{}\0", c.orig.as_deref().unwrap_or("\u{1}none"), c.new.as_deref().unwrap_or("\u{1}gone"));
    };
    let mut paths = json_paths::leaf_paths(&was);
    paths.extend(json_paths::leaf_paths(&will));
    paths.sort();
    paths.dedup();
    let value = |v: &Value, p: &[String]| json_paths::get(v, p).cloned().unwrap_or(Value::Null);
    let made = if c.orig.is_none() { "made\0" } else { "" };
    let keys: String = paths
        .iter()
        .filter(|p| json_paths::get(&was, p) != json_paths::get(&will, p))
        .map(|p| format!("{}={}>{}\0", p.join("."), value(&was, p), value(&will, p)))
        .collect();
    if keys.is_empty() { format!("{made}{new}\0") } else { format!("{made}{keys}") }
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

const NOT_ALL: &str = "but not all of it";
const NOT_BACK: &str = "The roll back failed too";

pub fn rolled_back_in_part(outcome: &Outcome) -> bool {
    outcome.out.iter().any(|l| matches!(l, Line::Say(text) if text.contains(NOT_ALL) || text.contains(NOT_BACK)))
}

fn roll_back(db: &Connection, state: &Path, id: Option<i64>, why: String, done_note: &str) -> String {
    let Some(id) = id else {
        return format!("{why}{done_note}");
    };
    let done = undo_files::revert_all(db, state, id, true).and_then(|left| {
        let note = match left.is_empty() {
            true => why.clone(),
            false => format!("{why}. Rolled back in part, with these left: {}", left.join("; ")),
        };
        change_history::finish(db, id, change_history::ROLLED_BACK, Some(&note)).map(|_| left)
    });
    match done {
        Ok(left) if left.is_empty() => format!("{why}{done_note}"),
        Ok(left) => {
            format!("{why}, so whystack put back what this run changed, {NOT_ALL}: {}", left.join("; "))
        }
        Err(e) => format!("{why}. {NOT_BACK}: {e}"),
    }
}

pub fn left_over(expect: &[Expect]) -> Vec<String> {
    expect
        .iter()
        .filter(|e| {
            let now = fs::read_to_string(&e.path).ok().and_then(|t| whystack_base::config_text::parse(&e.path, &t));
            now.as_ref().and_then(|v| json_paths::get(v, &e.at)) != e.value.as_ref()
        })
        .map(|e| {
            format!(
                "warning: {} {} is not back to its value from before the mode. Check it by hand",
                short(&e.path),
                e.at.join(".")
            )
        })
        .collect()
}

fn settle_first<'a, J: Job>(
    env: Env,
    job: &J,
    want: Option<&'a str>,
    out: &mut Vec<Line>,
) -> Result<(Env, Option<&'a str>), String> {
    if !job.settles() {
        return Ok((env, want));
    }
    if versions::pending(&env).is_empty() {
        versions::settle(&env.stack, &env.state)?;
        return Ok((env, want));
    }
    let env = match want {
        None => env,
        Some(sum) => {
            let mut ctx = Ctx::<J::State>::new(env, job.kind(), true)?;
            ctx.dry = false;
            let plan = finish_plan(&mut ctx, job, true);
            if plan.error.is_some() || plan.sum != sum {
                return Ok((ctx.env, want));
            }
            ctx.env
        }
    };
    out.extend(versions::settle(&env.stack, &env.state)?);
    Ok((env, None))
}

fn apply_inner<J: Job>(env: Env, job: &J, want: Option<&str>, out: &mut Vec<Line>) -> Result<(bool, bool), String> {
    let state = env.state.clone();
    let _lock = change_lock::lock(&state)?;
    let (env, want) = settle_first(env, job, want, out)?;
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
    let before: Vec<Option<String>> =
        plan.changes.iter().chain(&plan.kept).map(|c| fs::read_to_string(&c.real).ok()).collect();
    let writes_now = |before: &[Option<String>]| -> Result<Vec<Write>, String> {
        plan.changes
            .iter()
            .chain(&plan.kept)
            .zip(before.iter().cloned())
            .map(|(c, b)| {
                let mut write = to_write_from(c, Some(b))?;
                J::State::prepare_write(&ctx, c, &mut write)?;
                Ok(write)
            })
            .collect()
    };
    let first = writes_now(&before)?;
    let project = ctx.project.clone();
    let key = change_history::key(&state);
    let id = if first.is_empty() && plan.acts.is_empty() {
        None
    } else {
        let tx = ctx.db.unchecked_transaction().map_err(whystack_base::database::err)?;
        let id = change_history::begin(
            &tx,
            job.history(),
            &project,
            &ctx.kind,
            ctx.mode.as_deref(),
            &plan.acts,
            J::State::before(&ctx).or_else(|| {
                (!ctx.project.is_empty())
                    .then(|| json!({ "absent": true, "id": git_worktrees::project_id(Path::new(&ctx.project)) }))
            }),
        )?;
        for w in &first {
            change_history::add(&tx, id, &w.entry, key.as_ref())?;
        }
        tx.commit().map_err(whystack_base::database::err)?;
        Some(id)
    };
    let day_one = day_one::watch(&ctx, job.history(), &plan)?;
    let mut said = Vec::new();
    for (n, act) in plan.acts.iter().enumerate() {
        match run_acts::run_act(act, &state, &mut said) {
            Ok(undo) => {
                let undo = run_acts::undo_after_replace(&plan.acts[..n], act, undo);
                if let Some(id) = id {
                    change_history::set_undo(&ctx.db, id, n, &undo)?;
                }
            }
            Err(e) => {
                out.extend(said);
                return Err(roll_back(
                    &ctx.db,
                    &state,
                    id,
                    e,
                    ", so whystack put back what this run changed. Fix it, then run again",
                ));
            }
        }
    }
    out.extend(said);
    let mut writes = match writes_now(&before) {
        Ok(w) => w,
        Err(e) => return Err(roll_back(&ctx.db, &state, id, e, "")),
    };
    let last = J::State::last_write(&ctx);
    writes.sort_by_key(|w| Some(&w.path) == last.as_ref());
    if let Some(id) = id {
        for w in &writes {
            change_history::add(&ctx.db, id, &w.entry, key.as_ref())?;
        }
    }
    for w in &writes {
        let moved = (Some(&w.path) == last.as_ref()).then(|| J::State::moved(&ctx, &writes)).flatten();
        let done = match moved {
            Some(e) => Err(e),
            None => put(w),
        };
        if let Err(e) = done {
            return Err(roll_back(&ctx.db, &state, id, e, ""));
        }
    }
    out.extend(left_over(&ctx.expect).into_iter().map(Line::Say));
    for dir in &ctx.view.rmdirs {
        let _ = fs::remove_dir(dir);
    }
    let vault_key = change_history::key(&state);
    let tx = ctx.db.unchecked_transaction().map_err(whystack_base::database::err)?;
    if let Some(id) = id {
        change_history::finish(&tx, id, change_history::DONE, None)?;
        change_history::drop_copies(&tx, &project, Some(id))?;
        if let Some(day_one) = day_one {
            day_one.save(
                &tx,
                vault_key.as_ref(),
                &change_history::undos(&tx, id)?,
                change_history::started(&tx, id)?,
            )?;
        }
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
