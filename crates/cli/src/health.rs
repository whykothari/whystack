use crate::{fail, say};
use std::process::ExitCode;
use whystack_health::programs::program_versions::{self, CLI, UI, VERSION};
use whystack_health::{self as health, Level};
use whystack_stack::find_stack;

const OWN: (&str, &str) = (CLI, VERSION);

pub fn names(command: &str) -> bool {
    matches!(command, "doctor" | "cleanup" | "purge" | "migrate" | "self-update" | "version" | "--version")
}

fn flag(args: &[String], name: &str) -> Result<bool, String> {
    match args.iter().find(|a| *a != name) {
        Some(other) => Err(format!("unknown option {other}")),
        None => Ok(!args.is_empty()),
    }
}

fn find_stack() {
    match find_stack::cli_root(&std::env::current_exe().unwrap_or_default()) {
        Ok(stack) => find_stack::set_root(&stack),
        Err(_) => find_stack::forget_own(),
    }
}

fn told(done: Result<Vec<String>, String>) -> ExitCode {
    match done {
        Ok(said) => {
            said.iter().for_each(|line| say(line));
            ExitCode::SUCCESS
        }
        Err(e) => fail(&e, 1),
    }
}

fn doctor() -> ExitCode {
    let checks = health::doctor::run_doctor::doctor(OWN, UI);
    for check in &checks {
        println!("{}", check.line());
    }
    let count = |level| checks.iter().filter(|c| c.level == level).count();
    let (bad, warned) = (count(Level::Fail), count(Level::Warn));
    if bad > 0 {
        return fail(&format!("{bad} checks failed"), 1);
    }
    say(&if warned > 0 { format!("no check failed, and {warned} gave a warning") } else { "all checks pass".to_string() });
    ExitCode::SUCCESS
}

fn purge(yes: bool) -> ExitCode {
    match health::home::remove_whystack::purge(yes) {
        Ok(done) => {
            done.said.iter().for_each(|line| say(line));
            done.error.map_or(ExitCode::SUCCESS, |e| fail(&e, 1))
        }
        Err(e) => fail(&e, 1),
    }
}

pub fn run(command: &str, args: &[String]) -> ExitCode {
    let option = match command {
        "cleanup" | "migrate" => "--dry-run",
        "purge" => "--yes",
        _ => "",
    };
    let on = match flag(args, option) {
        Ok(on) => on,
        Err(e) => return fail(&e, 2),
    };
    if matches!(command, "version" | "--version") {
        println!("{}", program_versions::line(CLI, VERSION));
        return ExitCode::SUCCESS;
    }
    find_stack();
    match command {
        "doctor" => doctor(),
        "cleanup" => told(health::home::remove_leftovers::cleanup(on)),
        "purge" => purge(on),
        "migrate" => told(health::home::move_old_layout::migrate(on)),
        _ => told(health::programs::update_programs::self_update(&std::env::current_exe().unwrap_or_default())),
    }
}

pub fn warn_on_mismatch() {
    if let Some(said) = program_versions::check(OWN, UI) {
        eprintln!("whystack: warning: {said}");
    }
}
