use crate::terminal::{fail, print, say};
use std::process::ExitCode;
use whystack_engine::versions;
use whystack_stack::{Stack, find_stack, registry};

pub fn run(args: &[String]) -> ExitCode {
    let mut check = false;
    let mut modes = Vec::new();
    for a in args {
        match a.as_str() {
            "--check" => check = true,
            other if other.starts_with('-') => return fail(&format!("unknown option {other}"), 2),
            other => modes.push(other.to_string()),
        }
    }
    let stack = match find_stack::root().and_then(|root| Stack::load(&root)) {
        Ok(stack) => stack,
        Err(e) => return fail(&e, 1),
    };
    if check {
        let stale = registry::stale_modes(&stack);
        for mode in stale.iter().filter(|m| modes.is_empty() || modes.contains(m)) {
            println!("{mode}");
        }
        return ExitCode::SUCCESS;
    }
    let _held = match whystack_stack::repo::stack_writer() {
        Ok(lock) => lock,
        Err(e) => return fail(&e, 1),
    };
    match whystack_base::whystack_folders::state_dir().and_then(|state| versions::settle(&stack, &state)).and_then(
        |said| {
            print(&said);
            registry::refresh(&stack, &modes)
        },
    ) {
        Ok(done) => {
            say(&format!(
                "copied the listed skills into the plugin of: {}. Claude uses them at the next chat. Codex uses them when you pick the mode again",
                done.join(" ")
            ));
            ExitCode::SUCCESS
        }
        Err(e) => fail(&e, 1),
    }
}
