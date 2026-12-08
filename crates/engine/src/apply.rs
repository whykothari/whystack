use super::*;
use std::io::Write as _;
use write::{Write, put, to_write_from};

#[derive(Clone, Debug)]
pub enum Job {
    Mode(mode::ModeAsk),
    Link { dry: bool },
    Allow { domain: String, dir: PathBuf, yes: bool },
    Forget { quiet: bool },
    Edit(edit::Edit),
    Unlink,
}

pub struct Plan {
    pub out: Vec<Line>,
    pub changes: Vec<view::Change>,
    pub kept: Vec<view::Change>,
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

pub fn lock(state: &Path) -> Result<fs::File, String> {
    fs::create_dir_all(state).map_err(|e| format!("cannot make the state folder: {e}"))?;
    let file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(state.join("engine.lock"))
        .map_err(|e| format!("cannot open the engine lock: {e}"))?;
    file.lock().map_err(|e| format!("cannot take the engine lock: {e}"))?;
    Ok(file)
}

fn kind_of(job: &Job) -> &'static str {
    match job {
        Job::Mode(_) => "mode",
        Job::Link { .. } => "link",
        Job::Allow { .. } => "allow",
        Job::Forget { .. } => "forget",
        Job::Edit(_) => "edit",
        Job::Unlink => "unlink",
    }
}

fn allow(ctx: &mut Ctx, domain: &str, dir: &Path, yes: bool) -> Result<bool, String> {
    if !whystack_stack::text_checks::is_domain(domain) || domain.contains('/') {
        return Err(format!("not a domain: {domain}"));
    }
    let mut lines = Vec::new();
    let found = project::project_top(dir, &ctx.env.workspaces, &ctx.env.added, &mut lines);
    for l in lines {
        ctx.say(l);
    }
    let dir = found?;
    ctx.project = dir.display().to_string();
    project::no_links(&dir)?;
    let file = dir.join(".whystack/config.toml");
    let before = modefile::file_sum(ctx, &file);
    let added = modefile::project_allow(ctx, &dir, &[domain.to_string()])?;
    let row = ctx.owned(&dir)?;
    if added && (before.is_none() || row.as_ref().and_then(|r| r.approved.clone()) == before) {
        let mut row = row.clone().unwrap_or_else(|| Owned::new(&dir));
        row.approved = modefile::file_sum(ctx, &file);
        ctx.set_owned(&dir, Some(row));
    }
    if added {
        ctx.log_change(&file, "none", &format!("allowed {domain}"));
    } else {
        ctx.say(format!("{}/.whystack/config.toml allows {domain} already", short(&dir)));
    }
    let no_trust = row.as_ref().is_some_and(|r| r.codex_declined);
    if let Some(name) = row.and_then(|r| r.name) {
        let ask = mode::ModeAsk { name: Some(name), dir: dir.clone(), yes, no_trust, ..Default::default() };
        mode::run(ctx, &ask, !ctx.dry)?;
    } else if added {
        ctx.say(format!("added {domain} to {}/.whystack/config.toml. Run whystack mode <name> there to apply it.", short(&dir)));
    }
    Ok(true)
}

fn run_job(ctx: &mut Ctx, job: &Job, applying: bool) -> Result<(bool, Vec<String>), String> {
    match job {
        Job::Mode(ask) => mode::run(ctx, ask, applying).map(|a| (true, a)),
        Job::Link { dry } => link::run(ctx, *dry).map(|ok| (ok, Vec::new())),
        Job::Allow { domain, dir, yes } => allow(ctx, domain, dir, *yes).map(|ok| (ok, Vec::new())),
        Job::Forget { quiet } => forget::run(ctx, *quiet).map(|_| (true, Vec::new())),
        Job::Edit(edit) => edit::run(ctx, edit).map(|_| (true, Vec::new())),
        Job::Unlink => link::unlink(ctx).map(|ok| (ok, Vec::new())),
    }
}

fn sum_of(ctx: &Ctx, changes: &[view::Change]) -> String {
    let mut all = String::new();
    for c in changes {
        all.push_str(&format!("{}\0{}\0", c.real.display(), c.new.as_deref().unwrap_or("\u{1}gone")));
    }
    for a in &ctx.acts {
        all.push_str(&a.to_json().to_string());
    }
    if let Some(t) = &ctx.trust {
        all.push_str(&format!("trust {}", t.dir.display()));
        for (p, s) in &t.files {
            all.push_str(&format!("{}={}", p.display(), s.as_deref().unwrap_or("")));
        }
    }
    whystack_base::file_hash::sha256(all.as_bytes())
}

pub fn plan(job: &Job, applying: bool) -> Result<Plan, String> {
    let env = Env::load()?;
    let mut ctx = Ctx::new(env, kind_of(job), true)?;
    ctx.dry = !applying;
    Ok(finish_plan(&mut ctx, job, applying))
}

fn finish_plan(ctx: &mut Ctx, job: &Job, applying: bool) -> Plan {
    let result = run_job(ctx, job, applying);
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
        trust: ctx.trust.as_ref().map(|t| t.dir.clone()),
        project: ctx.project.clone(),
        changes,
        kept,
        error,
        ok,
    }
}

pub fn run_act(act: &Act, state: &Path, out: &mut Vec<Line>) -> Result<(), String> {
    match act {
        Act::Run { program, args, dir, stdin } => {
            let mut spec = Spec::new(program);
            spec.args(args).limit(whystack_stack::find_stack::CLI_LIMIT);
            if let Some(d) = dir {
                spec.current_dir(d);
            }
            if let Some(s) = stdin {
                spec.input(s.clone());
            }
            match run_program::run(&spec) {
                Ok(o) if o.ok => Ok(()),
                _ => Err(format!("{program} {} failed", args.first().map(String::as_str).unwrap_or(""))),
            }
        }
        Act::Link { src, dst } => link::place_now(src, dst, state, out),
        Act::Unlink { path } => fs::remove_file(path).map_err(|e| format!("cannot remove {}: {e}", short(path))),
        Act::Try { program, args } => {
            let mut spec = Spec::new(program);
            spec.args(args).limit(whystack_stack::find_stack::CLI_LIMIT);
            if !run_program::run(&spec).is_ok_and(|o| o.ok) {
                out.push(Line::Say(format!(
                    "{program} {} failed, so the whystack plugin is not installed there. Run whystack link again later",
                    args.join(" ")
                )));
            }
            Ok(())
        }
    }
}

fn changelog(state: &Path, log: &[(PathBuf, String, String)]) {
    if log.is_empty() {
        return;
    }
    let stamp = run_program::run_ok(Spec::new("date").arg("+%Y-%m-%d %H:%M")).unwrap_or_default();
    let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(state.join("changelog")) else {
        return;
    };
    for (path, from, text) in log {
        let _ = writeln!(file, "{}\t{}\t{}\t{from}\t{text}", stamp.trim(), part_of(path), short(path));
    }
}

pub fn part_of(path: &Path) -> &'static str {
    let p = path.display().to_string();
    let has = |s: &str| p.contains(s);
    if has("roles/") || has("tools/") || has("/.agents/skills/") || has("/.claude/skills/") {
        "skills"
    } else if p.ends_with("agents/stack.toml") {
        "stack"
    } else if has("agents/styles/") || has("/output-styles/") {
        "styles"
    } else if has("agents/claude/") || has("/.claude/") {
        "claude"
    } else if has("/.codex/") {
        "codex"
    } else if p.ends_with("agents/AGENTS.md") {
        "agents"
    } else if has("mods/") || has(".claude-plugin/") {
        "mods"
    } else {
        "repo"
    }
}

pub fn apply(job: &Job, want: Option<&str>) -> Outcome {
    match Env::load() {
        Ok(env) => apply_with(env, job, want),
        Err(e) => Outcome { out: vec![Line::Say(e)], ok: false, stale: false },
    }
}

pub fn apply_with(env: Env, job: &Job, want: Option<&str>) -> Outcome {
    let mut out = Vec::new();
    match apply_inner(env, job, want, &mut out) {
        Ok((ok, stale)) => Outcome { out, ok, stale },
        Err(e) => {
            out.push(Line::Say(e));
            Outcome { out, ok: false, stale: false }
        }
    }
}

fn apply_inner(env: Env, job: &Job, want: Option<&str>, out: &mut Vec<Line>) -> Result<(bool, bool), String> {
    let state = env.state.clone();
    let _lock = lock(&state)?;
    let mut ctx = Ctx::new(env, kind_of(job), false)?;
    ctx.dry = false;
    out.extend(undo::rollback_stale(&ctx.db, &state)?.into_iter().map(Line::Say));
    let plan = finish_plan(&mut ctx, job, true);
    let mut notes = Vec::new();
    if plan.error.is_none() && record::key(&state).is_none() {
        let kept: Vec<&Owned> = ctx.owned.values().flatten().filter(|o| o.plain_old()).collect();
        if let Some((o, at)) = kept.iter().find_map(|o| o.secret_old().map(|at| (o, at))) {
            return Err(format!(
                "no vault key from the Keychain or secret-tool, and the old settings of {} hold a secret: {at}. Nothing changed. Allow whystack in the Keychain, or install secret-tool on Linux, then run the command again",
                short(&o.dir)
            ));
        }
        for o in kept {
            notes.push(Line::Say(format!("no vault key from the Keychain or secret-tool, so whystack saves the old settings of {} with no seal. They hold no secret", short(&o.dir))));
        }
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
        if let Err(e) = run_act(act, &state, &mut said) {
            out.extend(said);
            return Err(format!("{e}, so whystack stopped and wrote no file"));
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
    let codex_home = ctx.env.codex_home();
    writes.sort_by_key(|w| ctx.trust.is_some() && w.path == codex_home);
    let project = ctx.project.clone();
    let before = (!project.is_empty())
        .then(|| mode_record::load(&ctx.db, Path::new(&project)).ok().flatten())
        .flatten()
        .map(|o| o.to_json());
    let id = if writes.is_empty() && plan.acts.is_empty() {
        None
    } else {
        let key = record::key(&state);
        let tx = ctx.db.unchecked_transaction().map_err(whystack_base::database::err)?;
        let id = record::begin(&tx, &project, &ctx.kind, ctx.mode.as_deref(), &plan.acts, before)?;
        for w in &writes {
            record::add(&tx, id, &w.entry, key.as_ref())?;
        }
        tx.commit().map_err(whystack_base::database::err)?;
        Some(id)
    };
    for (n, w) in writes.iter().enumerate() {
        let trust_now = ctx.trust.as_ref().filter(|_| w.path == codex_home);
        let moved = trust_now.and_then(|t| {
            let changed = t.files.iter().find(|(p, s)| whystack_base::file_hash::hash_of(&fs::read_to_string(p).ok()) != *s).map(|(p, _)| p.clone());
            let added = project::codex_files(&t.dir).into_iter().map(|f| t.dir.join(f)).find(|p| !t.files.iter().any(|(q, _)| q == p) && !writes.iter().any(|w| w.path == *p));
            changed.or(added)
        });
        let done = match moved {
            Some(p) => Err(format!("{} changed during the apply, so whystack trusted nothing in Codex and rolled back. Run again", short(&p))),
            None => put(w),
        };
        if let Err(e) = done {
            let mut skipped = Vec::new();
            for back in writes[..n].iter().rev() {
                let _ = undo::revert(&back.entry, &mut skipped);
            }
            if let Some(id) = id {
                record::finish(&ctx.db, id, record::ROLLED_BACK, Some(&e))?;
            }
            return Err(e);
        }
    }
    for dir in &ctx.view.rmdirs {
        let _ = fs::remove_dir(dir);
    }
    let vault_key = record::key(&state);
    let tx = ctx.db.unchecked_transaction().map_err(whystack_base::database::err)?;
    if let Some(id) = id {
        record::finish(&tx, id, record::DONE, None)?;
        record::drop_copies(&tx, &project, Some(id))?;
    }
    for (dir, row) in &ctx.owned {
        match row {
            Some(row) => mode_record::save(&tx, row, vault_key.as_ref())?,
            None => mode_record::remove(&tx, dir)?,
        }
    }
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
    changelog(&state, &ctx.log);
    Ok((plan.ok, false))
}

pub fn report(plan: &Plan) -> Vec<String> {
    let claude = Env::load().map(|e| e.claude_json()).ok();
    plan.changes
        .iter()
        .map(|c| {
            let text = match (&c.new, Some(&c.real) == claude.as_ref()) {
                (Some(t), true) => serde_json::from_str::<Value>(t)
                    .map(|v| json!({ "projects": { &plan.project: v["projects"][&plan.project] } }).to_string())
                    .unwrap_or_else(|_| t.clone()),
                (t, _) => t.clone().unwrap_or_default(),
            };
            let text = if c.new.is_none() { Value::Null } else { json!(text) };
            json!({ "path": c.real.display().to_string(), "text": text }).to_string()
        })
        .collect()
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
