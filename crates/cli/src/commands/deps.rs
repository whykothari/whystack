use crate::terminal::{fail, told};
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
    told(whystack_stack::roles::write_deps(&root).map(|done| vec![done]))
}
