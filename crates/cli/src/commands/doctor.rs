use super::{own_stack, version::OWN};
use crate::terminal::{fail, flag, say};
use std::process::ExitCode;
use whystack_health::programs::program_versions::UI;
use whystack_health::{Level, doctor::run_doctor};

pub fn run(args: &[String]) -> ExitCode {
    if let Err(e) = flag(args, "") {
        return fail(&e, 2);
    }
    own_stack();
    let checks = run_doctor::doctor(OWN, UI);
    for check in &checks {
        println!("{}", check.line());
    }
    let count = |level| checks.iter().filter(|c| c.level == level).count();
    let (bad, warned) = (count(Level::Fail), count(Level::Warn));
    if bad > 0 {
        return fail(&format!("{bad} checks failed"), 1);
    }
    say(&if warned > 0 {
        format!("no check failed, and {warned} gave a warning")
    } else {
        "all checks pass".to_string()
    });
    ExitCode::SUCCESS
}
