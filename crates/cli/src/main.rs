mod health;
mod init;
mod mode;
mod stack_cmds;

use std::io::IsTerminal;
use std::path::PathBuf;
use std::process::ExitCode;
use whystack_engine::{self as engine, Job, Line, Outcome};
use whystack_projects::top;
use whystack_stack::setup;

pub fn say(text: &str) {
    println!("whystack: {text}");
}

pub fn fail(text: &str, code: u8) -> ExitCode {
    eprintln!("whystack: {text}");
    ExitCode::from(code)
}

pub fn print(out: &[Line]) {
    for line in out {
        match line {
            Line::Say(t) => say(t),
            Line::Raw(t) => println!("{t}"),
        }
    }
}

pub fn done(outcome: Outcome) -> ExitCode {
    print(&outcome.out);
    if outcome.stale {
        return fail("the files changed after the plan, so nothing changed. Run again", 1);
    }
    if outcome.ok { ExitCode::SUCCESS } else { ExitCode::from(1) }
}

pub fn ask(question: &str) -> bool {
    if !std::io::stdin().is_terminal() {
        return false;
    }
    print!("{question} [y/N] ");
    let _ = std::io::Write::flush(&mut std::io::stdout());
    let mut reply = String::new();
    let _ = std::io::stdin().read_line(&mut reply);
    matches!(reply.trim(), "y" | "Y" | "yes")
}

pub fn folder(arg: Option<&str>) -> Result<PathBuf, String> {
    let dir = arg.unwrap_or(".");
    std::fs::canonicalize(dir).map_err(|_| format!("{dir} is no folder"))
}

fn link(args: &[String]) -> ExitCode {
    let mut dry = false;
    for a in args {
        match a.as_str() {
            "--roles" => return fail("link takes no roles now: this computer gets core only. Pick a mode per project with: whystack mode <name> <folder>", 2),
            "--dry-run" => dry = true,
            other => return fail(&format!("unknown option {other}"), 2),
        }
    }
    if dry {
        return match engine::plan(&Job::Link { dry: true }, false) {
            Ok(plan) => {
                print(&plan.out);
                match &plan.error {
                    Some(e) => fail(e, 1),
                    None => ExitCode::SUCCESS,
                }
            }
            Err(e) => fail(&e, 1),
        };
    }
    done(engine::apply(&Job::Link { dry: false }, None))
}

fn allow(args: &[String]) -> ExitCode {
    let yes = args.iter().any(|a| a == "--yes");
    let args: Vec<String> = args.iter().filter(|a| *a != "--yes").cloned().collect();
    let domain = args.first().cloned().unwrap_or_default();
    if !whystack_stack::rules::is_domain(&domain) {
        return fail(&format!("not a domain: {domain}"), 2);
    }
    let dir = match folder(args.get(1).map(String::as_str)) {
        Ok(d) => d,
        Err(e) => return fail(&e, 1),
    };
    forget(false);
    done(engine::apply(&Job::Allow { domain, dir, yes }, None))
}

pub fn forget(quiet: bool) {
    let gone = whystack_base::store::open().is_ok_and(|db| engine::forget::any_gone(&db));
    if gone {
        let outcome = engine::apply(&Job::Forget { quiet }, None);
        print(&outcome.out);
    }
}

fn status(args: &[String]) -> ExitCode {
    let quiet = args.first().is_some_and(|a| a == "--quiet");
    forget(quiet);
    let Ok(root) = setup::root() else {
        return fail("no stack found", 1);
    };
    let shown = setup::short(&root);
    if top::git_top(&root).as_deref() != Some(root.as_path()) {
        say(&format!("{shown} is not a git repo, so whystack has no changes to count"));
        return ExitCode::SUCCESS;
    }
    let count = whystack_base::runner::run_ok(
        whystack_base::runner::Spec::new("git").arg("-C").arg(&root).args(["status", "--porcelain"]),
    )
    .map_or(0, |t| t.lines().count());
    if count == 0 {
        if !quiet {
            say("no local changes");
        }
    } else {
        say(&format!("{count} files changed in {shown}. Commit them with git when you are ready"));
    }
    ExitCode::SUCCESS
}

fn undo(args: &[String]) -> ExitCode {
    let target = if args.first().is_some_and(|a| a == "--computer") {
        PathBuf::new()
    } else {
        let dir = match folder(args.first().map(String::as_str)) {
            Ok(d) => d,
            Err(e) => return fail(&e, 1),
        };
        let env = match engine::Env::load() {
            Ok(env) => env,
            Err(e) => return fail(&e, 1),
        };
        let mut said = Vec::new();
        match top::project_top(&dir, &env.workspaces, &env.added, &mut said) {
            Ok(t) => t,
            Err(e) => return fail(&e, 1),
        }
    };
    let env = match engine::Env::load() {
        Ok(env) => env,
        Err(e) => return fail(&e, 1),
    };
    match engine::undo::undo(env, &target) {
        Ok(out) => {
            print(&out);
            ExitCode::SUCCESS
        }
        Err(e) => fail(&e, 1),
    }
}

fn applied(dir: Option<&str>) -> ExitCode {
    match setup::cli_root(&std::env::current_exe().unwrap_or_default()) {
        Ok(stack) => setup::set_root(&stack),
        Err(_) => setup::forget_own(),
    }
    if let Some((top, name)) = whystack_projects::owned::applied(std::path::Path::new(dir.unwrap_or("."))) {
        println!("{name}\t{}", top.display());
    }
    ExitCode::SUCCESS
}

fn mcp(args: &[String]) -> ExitCode {
    let mut write = false;
    for a in args {
        match a.as_str() {
            "--write" => write = true,
            other => return fail(&format!("unknown option {other}"), 2),
        }
    }
    match whystack_mcp::serve(write) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => fail(&format!("the MCP server stopped: {e}"), 1),
    }
}

fn state_writable() -> Result<(), String> {
    let state = whystack_base::paths::state_dir()?;
    if !state.is_dir() {
        return Ok(());
    }
    let probe = state.join(format!(".write-{}", std::process::id()));
    match std::fs::File::create(&probe) {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            Ok(())
        }
        Err(_) => Err(format!(
            "cannot write {}. When an agent runs whystack, its sandbox blocks this. Use the whystack MCP tools, or ask the user to run the command in a terminal",
            setup::short(&state)
        )),
    }
}

fn usage() {
    println!("{}", USAGE);
}

fn main() -> ExitCode {
    if whystack_base::refuse_test_build("whystack") {
        return ExitCode::from(1);
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "mode") && args.get(1).is_some_and(|a| a == "--applied") {
        return applied(args.get(2).map(String::as_str));
    }
    let early = args.get(1..).unwrap_or_default();
    match args.first().map(String::as_str) {
        Some("init") => return init::init(early),
        Some("ui") => return init::ui(early),
        Some("sync") => return fail("whystack sync is gone. The home is a plain folder: keep it in git yourself, then run whystack link", 2),
        None | Some("help" | "-h" | "--help") => {
            usage();
            return ExitCode::SUCCESS;
        }
        Some(command) if health::names(command) => return health::run(command, early),
        _ => {}
    }
    if args.first().is_some_and(|a| a != "mcp") {
        health::warn_on_mismatch();
    }
    let exe = std::env::current_exe().unwrap_or_default();
    match setup::cli_root(&exe) {
        Ok(root) => setup::set_root(&root),
        Err(e) => return fail(&e, 1),
    }
    let rest = args.get(1..).unwrap_or_default();
    let writes = match args.first().map(String::as_str) {
        Some("mode") => rest.iter().any(|a| !a.starts_with('-')) && !rest.iter().any(|a| a == "--check" || a == "--dry-run"),
        Some("link") => !rest.iter().any(|a| a == "--dry-run"),
        Some("allow" | "undo" | "deps") => true,
        _ => false,
    };
    if writes && let Err(e) = state_writable() {
        return fail(&e, 1);
    }
    match args.first().map(String::as_str) {
        Some("mcp") => mcp(rest),
        Some("mode") => mode::run(rest),
        Some("link") => link(rest),
        Some("allow") => allow(rest),
        Some("status") => status(rest),
        Some("undo") => undo(rest),
        Some("check") => stack_cmds::check(),
        Some("deps") => stack_cmds::deps(),
        Some("log") => stack_cmds::log(rest.first().map(String::as_str)),
        Some("stats") => stack_cmds::stats(),
        Some(other) => fail(&format!("{other} is no command. Run whystack help"), 2),
        None => ExitCode::SUCCESS,
    }
}

const USAGE: &str = r#"Usage: whystack <command>

  status         Count the files changed in the stack. --quiet prints nothing when clean.
  log [part]     Show the changelog of this device. Parts: agents stack skills styles claude codex mods.
  check          Check skills, links, role configs, agents/stack.toml, MCP files, and both marketplaces.
  deps           Write the dependencies of each role in .claude-plugin/marketplace.json from inherit in its config.
  mode <name> [folder] [--yes] [--only-mode] [--check] [--dry-run]  Pick the mode of a project: a role, or a sub-role such as software-engineer. It writes
                 .whystack/config.toml at the top of the project and sets up the agents there. "none" removes it.
                 In a workspace, the top is the folder right inside it. A project that you added in
                 whystack-ui is a top too. When a project is no git repo, a git repo right inside it is a
                 project too. Elsewhere, it is the top of the git repo, else the nearest folder with
                 .whystack/config.toml, else the folder. A linked git worktree is no project: it is a worktree
                 of its main checkout, and the mode goes only to the worktree. "none" there gives back the
                 settings of the main checkout without its mode. A switch in the main checkout leaves its
                 worktrees alone. When a worktree folder is gone, mode and status remove its record.
                 No name prints the current mode. Start a new agent session after a switch.
                 --check names each file to approve and each file that whystack cannot read, and changes nothing.
                 --only-mode skips the other settings in the project file on this computer, and changes no line of them.
                 --dry-run writes nothing. It prints a JSON line with the new text of each file that the run would change.
  allow <domain> [folder] [--yes]  Let agent shell commands in a project reach a domain. It adds the domain to .whystack/config.toml.
  mcp [--write]  Run the MCP server for agents on stdin and stdout. It offers plan and read tools. --write adds the apply
                 tools, which the agent harness asks the user about before each run.
  stats          Count how often agents loaded each skill in the last 30 days.
  undo [folder | --computer]  Undo the last change that whystack made in a project, or with --computer on this computer.
  doctor         Check the home, the stack, the state folder, the records, the vault key, git, and the versions
                 of whystack-cli and whystack-ui. It changes nothing.
  cleanup [--dry-run]  Remove what a stopped run left: plan folders, installer scripts, and stack clones older than
                 1 day, and the mode records of worktrees that are gone.
  migrate [--dry-run]  Move a stack from the old layout, at the top of ~/.whystack, into ~/.whystack/stack.
  self-update    Get the newest whystack-cli and whystack-ui together. In a clone, use git pull.
  purge [--yes]  Take whystack off this computer: mode none in each project, the links to the stack, the records,
                 and the vault key. It keeps the stack and the programs. With no --yes it only lists the steps.
  version        Print the version. --version does the same.
  init [--default | --empty | --from <git URL or folder>]
                 Put a stack in ~/.whystack/stack. --default clones whystack-default from GitHub. --empty makes
                 roles/core, tools/, agents/, and both marketplaces. --from clones your stack, or links to a stack folder.
  ui [options]   Open whystack-ui, the page that shows and edits the stack. In a clone, it builds whystack-ui once.
  link           Link the agent files, the core skills and the skills of the tools that core uses, and unpack agents/stack.toml.
                 A role is never linked to the computer. Pick one per project with whystack mode.
                 --dry-run shows what the unpack changes and writes nothing."#;
