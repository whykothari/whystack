use super::*;
use whystack_providers::agents::adapters::claude::claude_json;
use mode_file::{approval_sum, file_sum, set_mcp_off, set_mode};

#[derive(Clone, Debug, Default)]
pub struct ModeAsk {
    pub name: Option<String>,
    pub dir: PathBuf,
    pub yes: bool,
    pub yes_for: Option<String>,
    pub check: bool,
    pub only: bool,
    pub mcp_off: Option<Vec<String>>,
    pub no_trust: bool,
}

pub struct Seen {
    pub dir: PathBuf,
    pub main: Option<PathBuf>,
    pub owned: Option<ProjectMode>,
    pub stale: Option<ProjectMode>,
    pub had: bool,
}

pub const NEEDS_YES: &str = "read each file named above, then run again with --yes";

pub fn modes(stack: &Stack) -> Vec<String> {
    let mut names: Vec<String> = stack
        .roles()
        .iter()
        .flat_map(|r| whystack_stack::stack_files::names_in(&stack.root.join(format!("roles/{r}/config"))))
        .filter_map(|n| n.strip_suffix(".toml").map(str::to_string))
        .collect();
    names.sort();
    names
}

pub fn find(ctx: &mut Ctx, ask: &ModeAsk) -> Result<Seen, String> {
    let mut lines = Vec::new();
    let found = project::project_top(&ask.dir, &ctx.env.workspaces, &ctx.env.added, &mut lines);
    for line in lines {
        ctx.say(line);
    }
    let dir = found?;
    let main = whystack_stack::repo::main_clone(&dir);
    let row = ctx.owned(&dir)?;
    let stale = row
        .as_ref()
        .and_then(|r| r.id.clone())
        .is_some_and(|id| !git_worktrees::is_project(&id, &dir));
    let had = !stale && row.as_ref().is_some_and(ProjectMode::has_mode);
    Ok(Seen {
        dir,
        main,
        owned: if stale { None } else { row.clone() },
        stale: if stale { row } else { None },
        had,
    })
}

pub fn show(ctx: &mut Ctx, seen: &Seen) {
    let project = seen.dir.join(".whystack/config.toml");
    let picked = ctx
        .read_json(&project)
        .ok()
        .flatten()
        .and_then(|v| v["mode"].as_str().map(str::to_string))
        .unwrap_or_default();
    let name = seen.owned.as_ref().and_then(|o| o.name.clone());
    match &name {
        Some(n) => ctx.say(format!("{} uses the mode {n}", short(&seen.dir))),
        None => ctx.say(format!("{} uses no mode", short(&seen.dir))),
    }
    if !picked.is_empty() && Some(&picked) != name.as_ref() {
        ctx.say(format!(
            "{} picks {picked}. Apply it with: whystack mode {picked} {}",
            short(&project),
            short(&seen.dir)
        ));
    }
}

pub fn run(ctx: &mut Ctx, ask: &ModeAsk, applying: bool) -> Result<Vec<String>, String> {
    let seen = find(ctx, ask)?;
    ctx.project = seen.dir.display().to_string();
    if seen.stale.is_some() && applying {
        return Err(format!(
            "whystack could not remove the mode record of the old worktree at {}. Fix the warning above, then run again",
            short(&seen.dir)
        ));
    }
    let Some(name) = ask.name.clone() else {
        show(ctx, &seen);
        return Ok(Vec::new());
    };
    ctx.mode = Some(name.clone());
    if name != "none" && !modes(&ctx.env.stack).contains(&name) {
        return Err(format!(
            "no mode named {name}. The modes: {}",
            modes(&ctx.env.stack).join(" ")
        ));
    }
    let dir = seen.dir.clone();
    project::no_links(&dir)?;
    let mut ask = ask.clone();
    if ask
        .yes_for
        .as_ref()
        .is_some_and(|s| *s == approval_sum(ctx, &dir))
    {
        ask.yes = true;
    }
    if name == "none" {
        return none(ctx, &ask, &seen).map(|_| Vec::new());
    }
    let project = dir.join(".whystack/config.toml");
    let mut asks = Vec::new();
    let mut approvals = Vec::new();
    if ctx.view.exists(&project) {
        let parsed = ctx
            .read_json(&project)
            .map_err(|_| format!("{} is not valid TOML", short(&project)))?
            .unwrap_or(json!({}));
        let mut body = parsed.clone();
        json_paths::del(&mut body, &["mode".into()]);
        let mut keys: Vec<String> = json_paths::leaf_paths(&body)
            .iter()
            .map(|p| p.join("."))
            .collect();
        keys.sort();
        keys.dedup();
        if !keys.is_empty() {
            ctx.say(format!(
                "{} changes the mode with: {}",
                short(&project),
                keys.join(", ")
            ));
            if ask.check {
                for p in json_paths::leaf_paths(&body) {
                    let value = json_paths::get(&body, &p).cloned().unwrap_or(Value::Null);
                    ctx.say(format!("setting: {} = {value}", p.join(".")));
                }
            }
            let sum = file_sum(ctx, &project);
            let approved = seen.owned.as_ref().and_then(|o| o.approved.clone());
            if approved != sum && !ask.only {
                approvals.push(".whystack/config.toml".to_string());
                if !ask.yes {
                    ctx.say("this computer has not approved the file, and it can come from someone else");
                    ctx.say("approve: .whystack/config.toml");
                    asks.push("project");
                }
            }
        }
    }
    let codex_cfg = whystack_providers::agents::adapters::codex::codex_config(&ctx.env.home);
    let mut codex_trust = ctx
        .read_json(&codex_cfg)
        .map_err(|_| "~/.codex/config.toml is not valid TOML, so nothing changed".to_string())?
        .and_then(|v| v["projects"][dir.display().to_string()]["trust_level"].as_str().map(str::to_string))
        .unwrap_or_default();
    if seen.stale.as_ref().is_some_and(|s| s.flag("codex", "trust")) && codex_trust == "trusted" {
        codex_trust.clear();
    }
    let tracked = if ctx.env.agents().on("codex") { project::codex_files(&dir) } else { Vec::new() };
    if codex_trust.is_empty() && !tracked.is_empty() && !ask.only && !ask.no_trust {
        approvals.extend(tracked.iter().cloned());
        if !ask.yes {
            ctx.say(format!(
                "the project has {}, so it can come from someone else. Codex reads these files only when whystack trusts the project, and then it uses all of them",
                tracked.join(" ")
            ));
            for f in &tracked {
                ctx.say(format!("approve: {f}"));
            }
            asks.push("codex");
        }
    }
    let codex_file = dir.join(".codex/config.toml");
    if ctx.view.exists(&codex_file) && ctx.read_json(&codex_file).is_err() {
        return Err(format!("{} is not valid TOML, so nothing changed", short(&codex_file)));
    }
    let settings = dir.join(".claude/settings.local.json");
    if ctx.view.exists(&settings) && ctx.read_json(&settings).is_err() {
        return Err(format!(
            "{}/.claude/settings.local.json is not valid JSON, so nothing changed",
            short(&dir)
        ));
    }
    if ask.check {
        let file = ctx.view.at(&project)?;
        ctx.env.stack.role_config(&name, Some(&file))?;
        let sum = approval_sum(ctx, &dir);
        ctx.say(format!("approval: {sum}"));
        return Ok(approvals);
    }
    if !asks.is_empty() {
        return Err(NEEDS_YES.to_string());
    }
    mode_steps::apply_mode(ctx, &ask, &seen, &name, codex_trust, tracked)?;
    Ok(approvals)
}

fn none(ctx: &mut Ctx, ask: &ModeAsk, seen: &Seen) -> Result<(), String> {
    let dir = &seen.dir;
    let project = dir.join(".whystack/config.toml");
    if let Some(row) = seen.owned.as_ref().filter(|o| o.has_mode()) {
        stop_mode::undo_ready(ctx, dir, row)?;
    }
    set_mode(ctx, &project, "none", true)?;
    if ask.check {
        return Ok(());
    }
    let approved = ctx.view.exists(&project)
        && seen.owned.as_ref().and_then(|o| o.approved.clone()) == file_sum(ctx, &project);
    if let Some(row) = seen.owned.as_ref().filter(|o| o.has_mode() && (seen.main.is_none() || seen.had)) {
        stop_mode::expect_none(ctx, dir, row)?;
    }
    stop_mode::unuse(ctx, dir, seen.owned.as_ref(), None)?;
    if let Some(main) = &seen.main
        && !seen.had
    {
        stop_mode::worktree_seed(ctx, dir, main)?;
    }
    set_mode(ctx, &project, "none", false)?;
    if approved && ctx.view.exists(&project) {
        let mut row = ctx.owned(dir)?.unwrap_or_else(|| ProjectMode::new(dir));
        row.approved = file_sum(ctx, &project);
        ctx.set_owned(dir, Some(row));
    }
    mode_steps::unhide(ctx, dir);
    match &seen.main {
        Some(main) => ctx.say(format!(
            "removed the mode from {}. It has the default settings of {} again. Start a new agent session there",
            short(dir),
            short(main)
        )),
        None => ctx.say(format!(
            "removed the mode from {}. Start a new agent session there",
            short(dir)
        )),
    }
    Ok(())
}

pub fn set_off(ctx: &mut Ctx, ask: &ModeAsk, project: &Path) -> Result<(), String> {
    if let Some(off) = &ask.mcp_off
        && !ask.only
    {
        set_mcp_off(ctx, project, off)?;
    }
    Ok(())
}

impl Job for ModeAsk {
    type State = ModeState;

    fn kind(&self) -> &'static str {
        "mode"
    }

    fn history(&self) -> &'static str {
        HISTORY
    }

    fn run(&self, ctx: &mut Ctx, applying: bool) -> Result<(bool, Vec<String>), String> {
        run(ctx, self, applying).map(|a| (true, a))
    }
}

pub fn report(plan: &Plan) -> Vec<String> {
    let claude = Env::load().map(|e| claude_json(&e.home)).ok();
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
