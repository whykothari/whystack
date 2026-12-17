pub mod check;
pub mod cleanup;
pub mod deps;
pub mod doctor;
pub mod init;
pub mod link;
pub mod log;
pub mod mode;
pub mod purge;
pub mod refresh;
pub mod registry;
pub mod self_update;
pub mod stats;
pub mod status;
pub mod ui;
pub mod undo;
pub mod version;

use crate::terminal::print;
use whystack_engine::{self as engine, mode::Forget};
use whystack_stack::find_stack;

pub fn own_stack() {
    match find_stack::cli_root(&std::env::current_exe().unwrap_or_default()) {
        Ok(stack) => find_stack::set_root(&stack),
        Err(_) => find_stack::forget_own(),
    }
}

pub fn forget(quiet: bool) {
    let gone = whystack_base::database::open().is_ok_and(|db| engine::mode::forget_worktrees::any_gone(&db));
    if gone {
        let outcome = engine::apply(&Forget { quiet, strict: false }, None);
        print(&outcome.out);
    }
}
