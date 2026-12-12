use super::forget;
use crate::terminal::{fail, say};
use std::process::ExitCode;
use whystack_base::run_program::{self, Spec};
use whystack_projects::project;
use whystack_stack::find_stack;

pub fn run(args: &[String]) -> ExitCode {
    let quiet = args.first().is_some_and(|a| a == "--quiet");
    forget(quiet);
    let Ok(root) = find_stack::root() else {
        return fail("no stack found", 1);
    };
    let shown = find_stack::short(&root);
    if project::git_top(&root).as_deref() != Some(root.as_path()) {
        say(&format!("{shown} is not a git repo, so whystack has no changes to count"));
        return ExitCode::SUCCESS;
    }
    let count = run_program::run_ok(Spec::new("git").arg("-C").arg(&root).args(["status", "--porcelain"]))
        .map_or(0, |t| t.lines().count());
    if count == 0 {
        if !quiet {
            say("no local changes");
        }
    } else {
        say(&format!("{count} files changed in {shown}. Commit them with git when you are ready"));
    }
    ExitCode::SUCCESS
}
