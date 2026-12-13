use super::own_stack;
use crate::terminal::{fail, flag, told};
use std::process::ExitCode;
use whystack_health::programs::update_programs;

pub fn run(args: &[String]) -> ExitCode {
    if let Err(e) = flag(args, "") {
        return fail(&e, 2);
    }
    own_stack();
    told(update_programs::self_update(&std::env::current_exe().unwrap_or_default()))
}
