use crate::terminal::{fail, say};
use std::process::ExitCode;
use whystack_stack::{Stack, find_stack};

pub fn run() -> ExitCode {
    let stack = match find_stack::root().and_then(|root| Stack::load(&root)) {
        Ok(stack) => stack,
        Err(e) => return fail(&e, 1),
    };
    let lines = stack.check();
    for line in &lines {
        say(line);
    }
    for mode in whystack_stack::registry::stale_modes(&stack) {
        say(&format!(
            "warning: mode {mode} needs Refresh: its copied skills differ from skills-registry/. Run: whystack refresh {mode}"
        ));
    }
    if !lines.is_empty() {
        return ExitCode::from(1);
    }
    say("all skills, links, configs, the stack, MCP files, and marketplaces pass");
    ExitCode::SUCCESS
}
