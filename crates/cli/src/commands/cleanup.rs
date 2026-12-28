use crate::terminal::{fail, flag, told};
use std::process::ExitCode;
use whystack_health::home::remove_leftovers;

pub fn run(args: &[String]) -> ExitCode {
    let dry = match flag(args, "--dry-run") {
        Ok(on) => on,
        Err(e) => return fail(&e, 2),
    };
    told(remove_leftovers::cleanup(dry))
}
