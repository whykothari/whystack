use crate::terminal::{fail, flag, say};
use std::process::ExitCode;
use whystack_health::home::remove_whystack;
use whystack_stack::find_stack;

pub fn run(args: &[String]) -> ExitCode {
    let yes = match flag(args, "--yes") {
        Ok(on) => on,
        Err(e) => return fail(&e, 2),
    };
    find_stack::load();
    match remove_whystack::purge(yes) {
        Ok(done) => {
            done.said.iter().for_each(|line| say(line));
            done.error.map_or(ExitCode::SUCCESS, |e| fail(&e, 1))
        }
        Err(e) => fail(&e, 1),
    }
}
