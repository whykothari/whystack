use crate::terminal::{fail, say};
use std::process::ExitCode;
use whystack_stack::find_stack;

pub fn run() -> ExitCode {
    let root = match find_stack::root() {
        Ok(root) => root,
        Err(e) => return fail(&e, 1),
    };
    let _held = match whystack_stack::repo::stack_writer() {
        Ok(lock) => lock,
        Err(e) => return fail(&e, 1),
    };
    match whystack_stack::roles::write_deps(&root) {
        Ok(done) => {
            say(&done);
            ExitCode::SUCCESS
        }
        Err(e) => fail(&e, 1),
    }
}
