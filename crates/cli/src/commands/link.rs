use crate::terminal::{done, fail, planned};
use std::process::ExitCode;
use whystack_engine::{self as engine, device::Link};

pub fn run(args: &[String]) -> ExitCode {
    let mut dry = false;
    for a in args {
        match a.as_str() {
            "--dry-run" => dry = true,
            other => return fail(&format!("unknown option {other}"), 2),
        }
    }
    if !dry {
        let _held = match whystack_stack::repo::stack_writer() {
            Ok(held) => held,
            Err(e) => return fail(&e, 1),
        };
        return done(engine::apply(&Link { dry: false }, None));
    }
    planned(engine::plan(&Link { dry: true }, false))
}
