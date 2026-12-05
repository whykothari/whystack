use super::*;

pub fn part_of(path: &str) -> String {
    let parts: Vec<&str> = path.split('/').collect();
    match parts.as_slice() {
        ["roles", role, "skills", skill, ..] => format!("{role}/{skill}"),
        ["roles", role, ..] => (*role).to_string(),
        [first, ..] => (*first).to_string(),
        [] => String::new(),
    }
}

pub fn main_clone(dir: &Path) -> Option<PathBuf> {
    if !dir.join(".git").is_file() {
        return None;
    }
    let git = |args: &[&str]| -> Option<String> {
        run_program::run_ok(Spec::new("git").arg("-C").arg(dir).args(args))
    };
    let dirs = git(&["rev-parse", "--absolute-git-dir", "--git-common-dir"])?;
    let mut lines = dirs.lines();
    let git_dir = fs::canonicalize(lines.next()?).ok()?;
    let common = fs::canonicalize(dir.join(lines.next()?)).ok()?;
    if git_dir == common {
        return None;
    }
    let list = git(&["worktree", "list", "--porcelain"])?;
    let first = list.split("\n\n").next()?;
    if first.lines().any(|l| l == "bare") {
        return None;
    }
    let mut main = fs::canonicalize(first.lines().next()?.strip_prefix("worktree ")?).ok()?;
    if main == common {
        let config = common.join("config");
        let config = config.to_str()?;
        let work = git(&["config", "--file", config, "core.worktree"])?;
        main = fs::canonicalize(common.join(work.trim())).ok()?;
    }
    (fs::canonicalize(dir).ok()? != main).then_some(main)
}

pub fn whystack(args: &[&str]) -> Result<String, String> {
    whystack_held(&lock_for(args)?, args)
}

pub fn lock_for(args: &[&str]) -> Result<RunLock, String> {
    if args.first().is_some_and(|a| WRITERS.contains(a)) {
        stack_writer()
    } else {
        Ok(one_at_a_time())
    }
}

pub fn whystack_held(held: &RunLock, args: &[&str]) -> Result<String, String> {
    run_cli(held, &crate::find_stack::cli(), args)
}

pub fn run_cli(held: &RunLock, cli: &Path, args: &[&str]) -> Result<String, String> {
    let out = run_out(held, cli, args)?;
    let mut output = out.stdout.clone();
    output.push_str(&out.stderr);
    Ok(json!({ "ok": out.ok, "output": output.trim_end() }).to_string())
}

pub fn whystack_split_held(
    held: &RunLock,
    args: &[&str],
) -> Result<(bool, String, String), String> {
    let out = run_out(held, &crate::find_stack::cli(), args)?;
    Ok((
        out.ok,
        out.stdout.clone(),
        out.stderr.trim_end().to_string(),
    ))
}

pub fn run_out(held: &RunLock, cli: &Path, args: &[&str]) -> Result<run_program::Output, String> {
    let root = root()?;
    let mut command = Spec::new(cli);
    if held.holds_file() {
        command.env("WHYSTACK_LOCKED", "1");
    }
    command
        .args(args)
        .current_dir(&root)
        .limit(crate::find_stack::CLI_LIMIT)
        .with_stderr();
    run_program::run(&command).map_err(|e| format!("cannot run whystack: {e}"))
}

pub fn check_json() -> Result<String, String> {
    let stack = crate::Stack::load(&root()?)?;
    let found = stack.check();
    let lines: Vec<String> = if found.is_empty() {
        vec![format!("whystack: {}", crate::check_all::PASS)]
    } else {
        found.iter().map(|l| format!("whystack: {l}")).collect()
    };
    Ok(json!({ "ok": found.is_empty(), "output": lines.join("\n") }).to_string())
}
