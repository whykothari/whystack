mod adapters;

use adapters::empty_files::EMPTY;
use std::fs;
use std::path::Path;
use whystack_base::run_program::{self, Spec};
use whystack_stack::find_stack;

fn git(dir: &Path, args: &[&str]) -> Result<(), String> {
    let out = run_program::run(Spec::new("git").args(args).current_dir(dir).limit(find_stack::CLI_LIMIT).with_stderr())
        .map_err(|e| format!("cannot run git: {e}"))?;
    if out.ok { Ok(()) } else { Err(format!("git {} failed: {}", args[0], out.stderr.trim())) }
}

pub fn own_history(dir: &Path) -> Result<(), String> {
    let old = dir.join(".git");
    if old.is_dir() {
        fs::remove_dir_all(&old).map_err(|e| format!("cannot remove {}: {e}", old.display()))?;
    }
    git(dir, &["init", "--quiet", "--initial-branch=main"])?;
    git(dir, &["add", "--all"])?;
    let who = ["-c", "user.name=whystack", "-c", "user.email=whystack@example.com", "-c", "commit.gpgsign=false"];
    git(dir, &[&who[..], &["commit", "--quiet", "--no-verify", "--message", "Start the stack"]].concat())
}

pub fn write_empty(dir: &Path) -> Result<(), String> {
    let keeps = ["skill-registry", "mcp-registry", "plugin-registry"].map(|d| (format!("{d}/.gitkeep"), ""));
    for (path, text) in EMPTY.map(|(p, t)| (p.to_string(), t)).into_iter().chain(keeps) {
        let full = dir.join(&path);
        let made = full.parent().map_or(Ok(()), fs::create_dir_all).and_then(|()| fs::write(&full, text));
        made.map_err(|e| format!("cannot write {path}: {e}"))?;
    }
    Ok(())
}
