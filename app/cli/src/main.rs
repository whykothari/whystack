mod mode;

use std::io::IsTerminal;
use std::path::PathBuf;
use std::process::ExitCode;
use whystack_core::engine::{self, Job, Line, Outcome};
use whystack_core::{setup, top};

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
                ExitCode::SUCCESS
            }
            Err(e) => fail(&e, 1),
        };
    }
    done(engine::apply(&Job::Link { dry: false }, None))
}

fn allow(args: &[String]) -> ExitCode {
    let domain = args.first().cloned().unwrap_or_default();
    if !whystack_core::stack::rules::is_domain(&domain) {
        return fail(&format!("not a domain: {domain}"), 2);
    }
    let dir = match folder(args.get(1).map(String::as_str)) {
        Ok(d) => d,
        Err(e) => return fail(&e, 1),
    };
    forget(false);
    done(engine::apply(&Job::Allow { domain, dir }, None))
}

pub fn forget(quiet: bool) {
    let gone = whystack_core::store::open().is_ok_and(|db| engine::forget::any_gone(&db));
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
    let count = whystack_core::runner::run_ok(
        whystack_core::runner::Spec::new("git").arg("-C").arg(&root).args(["status", "--porcelain"]),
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
    match std::env::var_os("WHYSTACK_STACK").filter(|d| !d.is_empty()) {
        Some(stack) => setup::set_root(std::path::Path::new(&stack)),
        None => setup::forget_own(),
    }
    if let Some((top, name)) = whystack_core::owned::applied(std::path::Path::new(dir.unwrap_or("."))) {
        println!("{name}\t{}", top.display());
    }
    ExitCode::SUCCESS
}

fn usage() {
    println!("Usage: whystack-cli <command>\n\n  mode <name> [folder] [--yes] [--only-mode] [--check] [--dry-run] [--mcp-off <JSON list>]\n  mode --applied [folder]\n  link [--dry-run]\n  allow <domain> [folder]\n  status [--quiet]\n  undo [folder | --computer]");
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "mode") && args.get(1).is_some_and(|a| a == "--applied") {
        return applied(args.get(2).map(String::as_str));
    }
    let exe = std::env::current_exe().unwrap_or_default();
    match setup::cli_root(&exe) {
        Ok(root) => setup::set_root(&root),
        Err(e) => return fail(&e, 1),
    }
    let rest = args.get(1..).unwrap_or_default();
    match args.first().map(String::as_str) {
        Some("mode") => mode::run(rest),
        Some("link") => link(rest),
        Some("allow") => allow(rest),
        Some("status") => status(rest),
        Some("undo") => undo(rest),
        None | Some("help" | "-h" | "--help") => {
            usage();
            ExitCode::SUCCESS
        }
        Some(other) => fail(&format!("{other} is no command. Run whystack help"), 2),
    }
}
