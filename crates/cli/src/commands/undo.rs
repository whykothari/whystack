use crate::terminal::{fail, folder, print};
use std::path::PathBuf;
use std::process::ExitCode;
use whystack_engine::{self as engine, Env};
use whystack_projects::project;

fn target(arg: Option<&str>, env: &Env) -> Result<PathBuf, String> {
    if arg == Some("--computer") {
        return Ok(PathBuf::new());
    }
    let dir = folder(arg)?;
    project::project_top(&dir, &env.workspaces, &env.added, &mut Vec::new())
}

pub fn run(args: &[String]) -> ExitCode {
    let env = match Env::load() {
        Ok(env) => env,
        Err(e) => return fail(&e, 1),
    };
    let target = match target(args.first().map(String::as_str), &env) {
        Ok(t) => t,
        Err(e) => return fail(&e, 1),
    };
    let done = match target.as_os_str().is_empty() {
        true => engine::device::restore::undo_computer(env),
        false => engine::undo(env, &target),
    };
    match done {
        Ok(out) => {
            print(&out);
            ExitCode::SUCCESS
        }
        Err(e) => fail(&e, 1),
    }
}
