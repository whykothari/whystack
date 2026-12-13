use crate::setup::root;
use serde_json::{Value, json};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, MutexGuard};
use std::thread;

pub const WORKTREE: &str = "worktree";
const MAX_TEXT: usize = 256 * 1024;
const MAX_COMMITS: &str = "60";

static RUN: Mutex<()> = Mutex::new(());

const LOCK_FILE: &str = ".whystack.lock";
const LOCK_WAIT: std::time::Duration = std::time::Duration::from_secs(30);

const WRITERS: [&str; 6] = ["link", "deps", "mode", "init", "allow", "refresh"];

pub struct RunLock {
    _run: MutexGuard<'static, ()>,
    file: Option<fs::File>,
}

impl RunLock {
    fn holds_file(&self) -> bool {
        self.file.is_some()
    }
}

pub fn one_at_a_time() -> RunLock {
    RunLock {
        _run: RUN.lock().unwrap_or_else(|poisoned| poisoned.into_inner()),
        file: None,
    }
}

pub fn stack_writer() -> Result<RunLock, String> {
    let mut lock = one_at_a_time();
    if std::env::var_os("WHYSTACK_LOCKED").is_some_and(|v| v == "1") {
        return Ok(lock);
    }
    let path = root()?.join(LOCK_FILE);
    if fs::symlink_metadata(&path).is_ok_and(|m| !m.is_file()) {
        return Err(format!(
            "{LOCK_FILE} in the stack is not a plain file, so the page does not use it; remove it"
        ));
    }
    let file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| format!("cannot open the lock {LOCK_FILE}: {e}"))?;
    let start = std::time::Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => break,
            Err(fs::TryLockError::WouldBlock) if start.elapsed() < LOCK_WAIT => {
                thread::sleep(std::time::Duration::from_millis(100))
            }
            Err(fs::TryLockError::WouldBlock) => {
                return Err(format!(
                    "another whystack holds {LOCK_FILE} in the stack. Wait for it to finish, then try again"
                ));
            }
            Err(fs::TryLockError::Error(e)) => {
                return Err(format!("cannot lock {LOCK_FILE}: {e}"));
            }
        }
    }
    lock.file = Some(file);
    Ok(lock)
}

pub fn git(args: &[&str]) -> Result<Vec<u8>, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(root()?)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cannot run git: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(out.stdout)
}

pub fn lines(bytes: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(bytes)
        .lines()
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

fn split_z(bytes: &[u8]) -> Vec<String> {
    bytes
        .split(|b| *b == 0)
        .filter(|part| !part.is_empty())
        .map(|part| String::from_utf8_lossy(part).into_owned())
        .collect()
}

pub fn is_git() -> bool {
    let top = git(&["rev-parse", "--show-toplevel"]).ok();
    let top = top
        .and_then(|out| lines(&out).pop())
        .and_then(|dir| fs::canonicalize(dir).ok());
    top.is_some() && top == root().ok()
}

pub fn current_branch() -> Result<String, String> {
    if !is_git() {
        return Ok(String::new());
    }
    Ok(lines(&git(&["branch", "--show-current"])?)
        .pop()
        .unwrap_or_default())
}

fn is_top(path: &str) -> bool {
    path.starts_with(".claude-plugin/") || path.starts_with(".agents/plugins/")
}

const STACK_FOLDERS: [&str; 6] = [
    "roles",
    "tools",
    "agents",
    "mods",
    "skills-registry",
    "mcp-registry",
];

fn to_page(path: &str) -> Option<String> {
    let first = path.split('/').next().unwrap_or("");
    (is_top(path) || STACK_FOLDERS.contains(&first)).then(|| path.to_string())
}

pub(crate) fn is_plain_file(root: &Path, path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_file()) && inside(root, path)
}

fn inside(root: &Path, path: &Path) -> bool {
    let (Ok(root), Some(Ok(parent))) =
        (fs::canonicalize(root), path.parent().map(fs::canonicalize))
    else {
        return false;
    };
    parent.starts_with(root)
}

fn paths(reference: &str, scope: &[&str]) -> Result<Vec<String>, String> {
    let list = if reference == WORKTREE && !is_git() {
        let root = root()?;
        let mut found = Vec::new();
        for path in scope {
            walk(&root, &root.join(path), &mut found);
        }
        found
    } else if reference == WORKTREE {
        let mut args = vec![
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
            "--",
        ];
        args.extend(scope);
        let root = root()?;
        split_z(&git(&args)?)
            .into_iter()
            .filter(|path| is_plain_file(&root, &root.join(path)))
            .collect()
    } else {
        let mut args = vec!["ls-tree", "-r", "-z", "--name-only", reference, "--"];
        args.extend(scope);
        split_z(&git(&args)?)
    };
    let mut list: Vec<String> = list.iter().filter_map(|p| to_page(p)).collect();
    list.sort();
    list.dedup();
    Ok(list)
}

fn walk(root: &Path, path: &Path, found: &mut Vec<String>) {
    if is_plain_file(root, path) {
        if let Some(rel) = path.strip_prefix(root).ok().and_then(Path::to_str) {
            found.push(rel.to_string());
        }
        return;
    }
    if !fs::symlink_metadata(path).is_ok_and(|m| m.is_dir()) {
        return;
    }
    let Ok(entries) = fs::read_dir(path) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let skip = entry.file_type().is_ok_and(|t| t.is_dir())
            && (name.starts_with('.') || name == "node_modules");
        if !skip {
            walk(root, &entry.path(), found);
        }
    }
}

fn to_text(bytes: Vec<u8>) -> Option<String> {
    if bytes.len() > MAX_TEXT {
        return None;
    }
    String::from_utf8(bytes).ok()
}

fn texts(reference: &str, paths: &[&String]) -> Result<Vec<Option<String>>, String> {
    if reference == WORKTREE {
        let root = root()?;
        return Ok(paths
            .iter()
            .map(|path| {
                let full = root.join(path);
                if !is_plain_file(&root, &full) {
                    return None;
                }
                fs::read(full).ok().and_then(to_text)
            })
            .collect());
    }
    cat_files(reference, paths)
}

fn wanted(path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    match parts.as_slice() {
        ["tools", _, "plugin.json" | "mcp.json"] => true,
        ["roles", _, _, "plugin.json" | "mcp.json"] => true,
        ["roles", _, mode, name] => name.strip_suffix(".toml") == Some(*mode),
        ["tools", _, "skills", _, _, ..] | ["roles", _, _, "skills", _, _, ..] => true,
        ["skills-registry", _, _, ..] => true,
        ["mcp-registry", name] => name.ends_with(".json"),
        [".claude-plugin", "marketplace.json"] | [".agents", "plugins", "marketplace.json"] => true,
        ["mods", _, ".claude-plugin", "plugin.json"] | ["mods", _, "hooks", "hooks.json"] => true,
        ["agents", ..] => true,
        _ => false,
    }
}

pub fn files_json(reference: &str) -> Result<String, String> {
    let scope = [
        "roles",
        "tools",
        "agents",
        "mods",
        "skills-registry",
        "mcp-registry",
        ".claude-plugin/marketplace.json",
        ".agents/plugins/marketplace.json",
    ];
    let all = paths(reference, &scope)?;
    let read: Vec<&String> = all
        .iter()
        .filter(|path| wanted(path) && !path.contains('\n'))
        .collect();
    let mut found = texts(reference, &read)?.into_iter();
    let files: Vec<Value> = all
        .iter()
        .map(|path| {
            let text = if read.contains(&path) {
                found.next().flatten()
            } else {
                None
            };
            json!({ "path": path, "text": text })
        })
        .collect();
    let files = crate::shelf::with_role_copies(files);
    Ok(json!({ "ref": reference, "files": files, "times": file_times(reference) }).to_string())
}

fn file_times(reference: &str) -> serde_json::Map<String, Value> {
    if reference == WORKTREE && !is_git() {
        return serde_json::Map::new();
    }
    let rev = if reference == WORKTREE {
        "HEAD"
    } else {
        reference
    };
    let log = git(&[
        "log",
        "--format=@%ct",
        "--name-only",
        rev,
        "--",
        "roles",
        "tools",
        crate::shelf::SKILLS,
        "mcp-registry",
    ]);
    parse_times(&String::from_utf8_lossy(&log.unwrap_or_default()))
}

fn parse_times(log: &str) -> serde_json::Map<String, Value> {
    let mut times = serde_json::Map::new();
    let mut at = 0_u64;
    for line in log.lines().filter(|line| !line.is_empty()) {
        if let Some(stamp) = line.strip_prefix('@') {
            at = stamp.parse().unwrap_or(0);
        } else if !times.contains_key(line) {
            times.insert(line.to_string(), json!(at));
        }
    }
    times
}

fn cat_files(reference: &str, paths: &[&String]) -> Result<Vec<Option<String>>, String> {
    let mut child = Command::new("git")
        .arg("-C")
        .arg(root()?)
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot run git: {e}"))?;
    let input: String = paths.iter().map(|p| format!("{reference}:{p}\n")).collect();
    let mut stdin = child.stdin.take().expect("stdin is piped");
    let writer = thread::spawn(move || stdin.write_all(input.as_bytes()));
    let mut out = Vec::new();
    child
        .stdout
        .take()
        .expect("stdout is piped")
        .read_to_end(&mut out)
        .map_err(|e| format!("cannot read git output: {e}"))?;
    let _ = writer.join();
    child
        .wait()
        .map_err(|e| format!("git cat-file failed: {e}"))?;

    let mut texts = Vec::with_capacity(paths.len());
    let mut rest = out.as_slice();
    for _ in paths {
        let end = rest
            .iter()
            .position(|b| *b == b'\n')
            .ok_or("git cat-file output ended early")?;
        let header = String::from_utf8_lossy(&rest[..end]).into_owned();
        rest = &rest[end + 1..];
        if header.ends_with(" missing") {
            texts.push(None);
            continue;
        }
        let size: usize = header
            .rsplit(' ')
            .next()
            .and_then(|s| s.parse().ok())
            .ok_or_else(|| format!("unexpected git cat-file header: {header}"))?;
        let blob = rest
            .get(..size)
            .ok_or("git cat-file output ended early")?
            .to_vec();
        rest = rest.get(size + 1..).unwrap_or_default();
        texts.push(to_text(blob));
    }
    Ok(texts)
}

pub fn changes_json(reference: &str) -> Result<String, String> {
    if !is_git() {
        return Ok(json!({ "ref": reference, "commits": [] }).to_string());
    }
    let out = git(&[
        "log",
        reference,
        "-n",
        MAX_COMMITS,
        "--no-merges",
        "--format=%x1e%h%x1f%as%x1f%s",
        "--name-only",
        "--",
        "roles",
        "agents",
        "skills-registry",
        "mcp-registry",
    ])?;
    let text = String::from_utf8_lossy(&out);
    let commits: Vec<Value> = text
        .split('\x1e')
        .filter(|chunk| !chunk.trim().is_empty())
        .filter_map(|chunk| {
            let mut rows = chunk.lines();
            let mut head = rows.next()?.split('\x1f');
            let (hash, date, subject) = (head.next()?, head.next()?, head.next()?);
            let mut parts: Vec<String> = rows
                .filter_map(to_page)
                .filter(|r| !r.is_empty())
                .map(|r| part_of(&r))
                .collect();
            parts.sort();
            parts.dedup();
            Some(json!({ "hash": hash, "date": date, "subject": subject, "parts": parts }))
        })
        .collect();
    Ok(json!({ "ref": reference, "commits": commits }).to_string())
}

fn part_of(path: &str) -> String {
    let parts: Vec<&str> = path.split('/').collect();
    match parts.as_slice() {
        ["roles", _, mode, "skills", skill, ..] => format!("{mode}/{skill}"),
        ["roles", _, mode, _, ..] => (*mode).to_string(),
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
        let out = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?;
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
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
    run_cli(held, &crate::setup::cli(), args)
}

fn run_cli(held: &RunLock, cli: &Path, args: &[&str]) -> Result<String, String> {
    let out = run_out(held, cli, args)?;
    let mut output = String::from_utf8_lossy(&out.stdout).into_owned();
    output.push_str(&String::from_utf8_lossy(&out.stderr));
    Ok(json!({ "ok": out.status.success(), "output": output.trim_end() }).to_string())
}

pub fn whystack_split_held(
    held: &RunLock,
    args: &[&str],
) -> Result<(bool, String, String), String> {
    let out = run_out(held, &crate::setup::cli(), args)?;
    Ok((
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).trim_end().to_string(),
    ))
}

fn run_out(held: &RunLock, cli: &Path, args: &[&str]) -> Result<std::process::Output, String> {
    let root = root()?;
    let mut command = Command::new(cli);
    if held.holds_file() {
        command.env("WHYSTACK_LOCKED", "1");
    }
    command
        .args(args)
        .current_dir(&root)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cannot run whystack: {e}"))
}

pub fn check_json() -> Result<String, String> {
    whystack(&["check"])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git(dir: &Path, args: &[&str]) {
        let ok = Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .arg("-C")
            .arg(dir)
            .args(args)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap()
            .success();
        assert!(ok, "git {args:?}");
    }

    #[test]
    fn main_clone_finds_the_clone_of_a_worktree() {
        let dir = std::env::temp_dir().join(format!("whystack-wt-{}", std::process::id()));
        fs::create_dir_all(dir.join("main")).unwrap();
        let dir = fs::canonicalize(&dir).unwrap();
        let (main, tree) = (dir.join("main"), dir.join("tree"));
        git(&main, &["init", "-q"]);
        git(&main, &["commit", "-q", "--allow-empty", "-m", "first"]);
        git(&main, &["worktree", "add", "-q", "../tree"]);

        assert_eq!(main_clone(&tree), Some(main.clone()));
        assert_eq!(main_clone(&main), None);
        assert_eq!(main_clone(&dir), None);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn main_clone_finds_the_checkout_of_a_submodule_worktree() {
        let dir = std::env::temp_dir().join(format!("whystack-sub-{}", std::process::id()));
        fs::create_dir_all(dir.join("lib")).unwrap();
        fs::create_dir_all(dir.join("top")).unwrap();
        let dir = fs::canonicalize(&dir).unwrap();
        git(&dir.join("lib"), &["init", "-q"]);
        git(
            &dir.join("lib"),
            &["commit", "-q", "--allow-empty", "-m", "first"],
        );
        let top = dir.join("top");
        git(&top, &["init", "-q"]);
        git(
            &top,
            &[
                "-c",
                "protocol.file.allow=always",
                "submodule",
                "add",
                "-q",
                "../lib",
                "lib",
            ],
        );
        git(&top.join("lib"), &["worktree", "add", "-q", "../../tree"]);

        assert_eq!(main_clone(&dir.join("tree")), Some(top.join("lib")));
        assert_eq!(main_clone(&top.join("lib")), None);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn main_clone_skips_a_separate_git_dir_with_no_checkout_on_record() {
        let dir = std::env::temp_dir().join(format!("whystack-sep-{}", std::process::id()));
        fs::create_dir_all(dir.join("main")).unwrap();
        let dir = fs::canonicalize(&dir).unwrap();
        let main = dir.join("main");
        git(&main, &["init", "-q", "--separate-git-dir", "../store"]);
        git(&main, &["commit", "-q", "--allow-empty", "-m", "first"]);
        git(&main, &["worktree", "add", "-q", "../tree"]);

        assert_eq!(main_clone(&dir.join("tree")), None);
        assert_eq!(main_clone(&main), None);
        git(
            &main,
            &["config", "core.worktree", &main.display().to_string()],
        );
        assert_eq!(main_clone(&dir.join("tree")), Some(main.clone()));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn knows_the_commands_that_write() {
        assert!(WRITERS.contains(&"deps") && WRITERS.contains(&"mode"));
        assert!(!WRITERS.contains(&"check") && !WRITERS.contains(&"status"));
    }

    #[test]
    fn keeps_the_newest_time_of_each_file() {
        let times =
            parse_times("@200\n\nroles/a/SKILL.md\n@100\n\nroles/a/SKILL.md\nroles/a/LICENSE\n");
        assert_eq!(times["roles/a/SKILL.md"], 200);
        assert_eq!(times["roles/a/LICENSE"], 100);
    }

    #[test]
    fn reads_each_mode_folder_of_a_role() {
        assert!(wanted("roles/marketing/cmo/cmo.toml"));
        assert!(wanted("roles/marketing/cmo/plugin.json"));
        assert!(wanted("roles/marketing/cmo/skills/logo/SKILL.md"));
        assert!(!wanted("roles/marketing/cmo/other.toml"));
        assert!(!wanted("roles/marketing/config/cmo.toml"));
        assert_eq!(
            part_of("roles/marketing/cmo/skills/logo/SKILL.md"),
            "cmo/logo"
        );
        assert_eq!(part_of("roles/marketing/cmo/cmo.toml"), "cmo");
    }

    #[test]
    fn shows_only_stack_paths() {
        assert_eq!(
            to_page("roles/core/core/plugin.json").as_deref(),
            Some("roles/core/core/plugin.json")
        );
        assert_eq!(
            to_page(".claude-plugin/marketplace.json").as_deref(),
            Some(".claude-plugin/marketplace.json")
        );
        assert_eq!(to_page("README.md"), None);
    }
}
