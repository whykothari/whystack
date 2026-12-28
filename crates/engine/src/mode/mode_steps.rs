use super::*;
use mode::{ModeAsk, Seen};
use mode_file::{file_sum, set_mode};
use whystack_stack::stack_files::strings;

pub fn unhide(ctx: &mut Ctx, dir: &Path) {
    if !project::is_git(dir) {
        return;
    }
    let Some(path) =
        run_program::run_ok(Spec::new("git").arg("-C").arg(dir).args(["rev-parse", "--git-path", "info/exclude"]))
    else {
        return;
    };
    let path = PathBuf::from(path.trim());
    let exclude = if path.is_absolute() { path } else { dir.join(path) };
    let Ok(text) = fs::read_to_string(&exclude) else {
        return;
    };
    for line in [".claude/settings.local.json", ".codex/"] {
        if text.lines().any(|l| l == line) {
            ctx.say(format!(
                "{} hides {line} from git. An older whystack added that line. Remove it if you want git to see the file",
                short(&exclude)
            ));
        }
    }
}

fn install_missing(ctx: &mut Ctx, pick: &Value) -> Result<(), String> {
    let market = ctx.env.market();
    let known: Vec<String> = ctx
        .env
        .stack
        .plugins()
        .iter()
        .filter_map(|p| p.get("name").and_then(Value::as_str).map(str::to_string))
        .collect();
    let ours: Vec<String> = strings(&pick["plugins"])
        .into_iter()
        .filter_map(|p| p.strip_suffix(&format!("@{market}")).map(str::to_string))
        .collect();
    let unknown: Vec<&String> = ours.iter().filter(|p| !known.contains(p)).collect();
    if !unknown.is_empty() {
        let list: Vec<&str> = unknown.iter().map(|s| s.as_str()).collect();
        ctx.say(format!("warning: these names in inherit are no plugin in the stack: {}", list.join(" ")));
    }
    let agents = ctx.env.agents();
    let hashes = ctx.env.plugin_hashes();
    let repo = ctx.env.repo().to_path_buf();
    let sources: Vec<(String, String)> = ctx
        .env
        .stack
        .plugins()
        .iter()
        .filter_map(|p| Some((p.get("name")?.as_str()?.to_string(), p.get("source")?.as_str()?.to_string())))
        .collect();
    let missing: Vec<String> = ours
        .into_iter()
        .filter(|p| known.contains(p))
        .filter(|p| {
            let source = sources.iter().find(|(n, _)| n == p).map(|(_, s)| s.clone()).unwrap_or_default();
            let now = plugins::plugin_hash(&repo.join(source));
            ["claude", "codex"].iter().any(|tool| {
                agents.on(tool)
                    && run_program::find(tool).is_some()
                    && ctx.state_file(&hashes.join(format!("{tool}.{market}.{p}"))).map(|t| t.trim().to_string())
                        != Some(now.clone())
            })
        })
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    let verb = if ctx.dry { "would install" } else { "installs" };
    ctx.say(format!(
        "{verb} the plugins of this mode in Claude and Codex, off outside this project: {}",
        missing.join(" ")
    ));
    if plugins::register(ctx, Some(&missing)).is_err() {
        ctx.say(
            "warning: whystack could not install the plugins of this mode. Run whystack link, then pick the mode again",
        );
    }
    Ok(())
}

pub fn apply_mode(
    ctx: &mut Ctx,
    ask: &ModeAsk,
    seen: &Seen,
    name: &str,
    codex_trust: String,
    tracked: Vec<String>,
) -> Result<(), String> {
    let dir = seen.dir.clone();
    let project = dir.join(".whystack/config.toml");
    let project_copy = ctx.view.at(&project)?;
    let settings_from = (!ask.only).then_some(project_copy.as_path());
    let stack = Stack::load(ctx.env.repo())?;
    let mut cfg = stack.role_config(name, settings_from)?;
    let own = settings_from.and_then(|f| whystack_stack::stack_files::toml_json(f).ok()).unwrap_or_default();
    let skipped: Vec<&str> = ["network", "claude", "codex"].into_iter().filter(|k| !own[*k].is_null()).collect();
    if !skipped.is_empty() {
        ctx.say(format!(
            "whystack skips [{}] in .whystack/config.toml. A mode sets only skills, plugins, and MCP servers, so set agent settings in each agent",
            skipped.join("], [")
        ));
    }
    if !own["mcp"].is_null() {
        ctx.say("whystack skips mcp in .whystack/config.toml. An MCP server comes with its plugin, so name the plugin in inherit");
    }
    if let Some(off) = &ask.mcp_off {
        cfg["mcp_off"] = json!(off);
    }
    let pick = stack.role_pick(name, &cfg, settings_from)?;
    install_missing(ctx, &pick)?;
    let defaults = adapters::main_defaults(ctx, seen.main.as_deref())?;
    if let Some(row) = seen.owned.as_ref().filter(|o| o.has_mode()) {
        stop_mode::undo_ready(ctx, &dir, row)?;
    }
    set_mode(ctx, &project, name, true)?;
    mode::set_off(ctx, ask, &project)?;
    stop_mode::unuse(ctx, &dir, seen.owned.as_ref())?;
    if let Some(main) = &seen.main
        && !seen.had
    {
        stop_mode::worktree_seed(ctx, &dir, main)?;
    }
    set_mode(ctx, &project, name, false)?;
    unhide(ctx, &dir);
    let mut row = ProjectMode::new(&dir);
    row.name = Some(name.to_string());
    row.worktree = seen.main.clone();
    row.id = git_worktrees::project_id(&dir);
    let choices = skip_loaded::Choices::of(ask, name, seen.owned.as_ref());
    let values = skip_loaded::values(ctx, &stack, &dir, &pick, &choices);
    row.duplicates = choices.to_json();
    ctx.domain.choices = row.duplicates.clone();
    let mcp_off = strings(&cfg["mcp_off"]);
    let agents = ctx.env.agents();
    let active = |w: &dyn adapters::ModeAdapter| w.project_ids().iter().any(|id| agents.on(id));
    let (skills, servers) = if adapters::all().iter().any(|w| active(*w)) {
        (skip_loaded::picked_skills(&stack, &pick), adapters::project_mcp::selected(&stack, &pick, &mcp_off)?)
    } else {
        Default::default()
    };
    let job = adapters::ModeJob {
        skills: &skills,
        servers: &servers,
        agents: &agents,
        dir: &dir,
        ask,
        values: &values,
        mcp_off: &mcp_off,
        defaults: &defaults,
        codex_trust: &codex_trust,
        tracked: &tracked,
    };
    let mut waiting = Vec::new();
    for writer in adapters::all() {
        if agents.on(writer.id()) || active(*writer) {
            writer.apply(ctx, &job, &mut row)?;
        } else if agents.waiting(writer.id()) {
            waiting.push(whystack_providers::agents::connected_agents::name_of(writer.id()).to_string());
        }
    }
    if !waiting.is_empty() {
        ctx.say(format!(
            "{} {} not connected to whystack, so the mode leaves {} out. Connect on the Providers page, then pick the mode again",
            waiting.join(", "),
            if waiting.len() > 1 { "are" } else { "is" },
            if waiting.len() > 1 { "them" } else { "it" }
        ));
    }
    if !ask.only && ctx.view.exists(&project) {
        row.approved = file_sum(ctx, &project);
    }
    ctx.set_owned(&dir, Some(row));
    ctx.say(format!("{} now uses the mode {name}.", short(&dir)));
    adapters::project_skills::session_notes(ctx, &agents);
    if project::is_git(&dir) {
        ctx.say(format!("{} holds the pick. Commit it, or leave it out of git: that is your call.", short(&project)));
    } else {
        ctx.say(format!("{} holds the pick.", short(&project)));
        if !agents.on("claude") {
            return Ok(());
        }
        ctx.say(format!(
            "The project has no git, so start Claude in {} itself. A Claude session in a subfolder gets no mode.",
            short(&dir)
        ));
        ctx.say(format!(
            "To start Claude in a subfolder, run: claude --settings {}/.claude/settings.local.json",
            short(&dir)
        ));
        ctx.say("That gives the settings of the mode, but not its MCP servers.");
    }
    Ok(())
}
