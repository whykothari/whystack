use crate::terminal::{fail, flag};
use std::process::ExitCode;
use whystack_health::programs::program_versions::{self, CLI, UI, VERSION};

pub const OWN: (&str, &str) = (CLI, VERSION);

pub fn run(args: &[String]) -> ExitCode {
    if let Err(e) = flag(args, "") {
        return fail(&e, 2);
    }
    println!("{}", program_versions::line(CLI, VERSION));
    ExitCode::SUCCESS
}

pub fn warn_on_mismatch() {
    if let Some(said) = program_versions::check(OWN, UI) {
        eprintln!("whystack: warning: {said}");
    }
}
