//! Read the whystack repo through git, at the working tree or at a branch.

use crate::setup::{root, stack_prefix};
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

// Commands that change files, or that take seconds, run one at a time. Each page still gets a full result.
static RUN: Mutex<()> = Mutex::new(());

/// The lock file that whystack and whystack-ui share, in the stack root. Each writer holds an flock on it, which
/// the system lets go when the process ends, so an old lock never stays.
const LOCK_FILE: &str = ".whystack.lock";
const LOCK_WAIT: std::time::Duration = std::time::Duration::from_secs(30);

/// The whystack commands that write the stack. They run under the lock file. Others only read.
const WRITERS: [&str; 5] = ["link", "deps", "mode", "init", "allow"];

/// A lock of this process, and for a writer of the stack also the lock file that the whystack command takes.
/// It goes when it drops. A whystack child that runs while the file is held gets WHYSTACK_LOCKED=1, so it does
/// not wait for its parent.
pub struct RunLock {
    _run: MutexGuard<'static, ()>,
    file: Option<fs::File>,
}

impl RunLock {
    fn holds_file(&self) -> bool {
        self.file.is_some()
    }
}

/// The lock of this process only, for a command that reads. A stack that you cannot write still works.
pub fn one_at_a_time() -> RunLock {
    RunLock {
        _run: RUN.lock().unwrap_or_else(|poisoned| poisoned.into_inner()),
        file: None,
    }
}

/// The lock of every writer of the stack: the lock of this process, and an flock on the lock file.
pub fn stack_writer() -> Result<RunLock, String> {
    let mut lock = one_at_a_time();
    // whystack-ui that a whystack command started while it holds the lock does not wait for it.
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

/// True when the stack is the top of its own git repo. A whystack home can be a plain folder.
pub fn is_git() -> bool {
    let top = git(&["rev-parse", "--show-toplevel"]).ok();
    let top = top
        .and_then(|out| lines(&out).pop())
        .and_then(|dir| fs::canonicalize(dir).ok());
    top.is_some() && top == root().ok()
}

/// The branch of the stack, or "" when the stack has no git.
pub fn current_branch() -> Result<String, String> {
    if !is_git() {
        return Ok(String::new());
    }
    Ok(lines(&git(&["branch", "--show-current"])?)
        .pop()
        .unwrap_or_default())
}

/// The page names files from the stack folder. The marketplace files stay at the top of the repo.
fn is_top(path: &str) -> bool {
    path.starts_with(".claude-plugin/") || path.starts_with(".agents/plugins/")
}

const STACK_FOLDERS: [&str; 4] = ["roles", "tools", "agents", "mods"];

/// "stack/" when the stack is in stack/ at this reference. Branches from before the split keep it at the top.
fn prefix_at(reference: &str) -> Result<&'static str, String> {
    if reference == WORKTREE {
        return Ok(stack_prefix(&root()?));
    }
    let found = git(&["ls-tree", "--name-only", reference, "--", "stack/roles"])?;
    Ok(if found.is_empty() { "" } else { "stack/" })
}

fn to_repo(path: &str, prefix: &str) -> String {
    if is_top(path) {
        path.to_string()
    } else {
        format!("{prefix}{path}")
    }
}

/// The page name of a repo path in either layout, or None for a path outside the stack, such as app/.
fn to_page(path: &str) -> Option<String> {
    if is_top(path) {
        return Some(path.to_string());
    }
    let rest = path.strip_prefix("stack/").unwrap_or(path);
    let first = rest.split('/').next().unwrap_or("");
    STACK_FOLDERS.contains(&first).then(|| rest.to_string())
}

/// A symlink in the repo can point out of it, so the page reads plain files only, and only in a folder that is
/// in the repo with each link on the way followed: a linked parent such as agents -> elsewhere leaves it out.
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

/// Every file at a reference under these paths. The working tree adds new files that git does not ignore.
fn paths(reference: &str, scope: &[&str]) -> Result<Vec<String>, String> {
    let prefix = prefix_at(reference)?;
    let scope: Vec<String> = scope.iter().map(|s| to_repo(s, prefix)).collect();
    let scope: Vec<&str> = scope.iter().map(String::as_str).collect();
    let list = if reference == WORKTREE && !is_git() {
        let root = root()?;
        let mut found = Vec::new();
        for path in &scope {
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

/// Every plain file under a path, relative to the root. It skips links, dot folders, and node_modules, as git would ignore them.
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

/// The text of each path, or None for a binary or a large file.
fn texts(reference: &str, paths: &[&String]) -> Result<Vec<Option<String>>, String> {
    if reference == WORKTREE {
        let (root, prefix) = (root()?, prefix_at(WORKTREE)?);
        return Ok(paths
            .iter()
            .map(|path| {
                let full = root.join(to_repo(path, prefix));
                if !is_plain_file(&root, &full) {
                    return None;
                }
                fs::read(full).ok().and_then(to_text)
            })
            .collect());
    }
    cat_files(reference, paths)
}

/// The Stack screens read these files. Of all other files under roles/, tools/, and agents/, they need only the name.
fn wanted(path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    match parts.as_slice() {
        ["roles" | "tools", _, "plugin.json" | "mcp.json"] => true,
        ["roles", _, "config", name] => name.ends_with(".toml"),
        ["roles" | "tools", _, "skills", _, "SKILL.md"] => true,
        ["roles" | "tools", _, "skills", _, "agents", "openai.yaml"] => true,
        // The marketplaces say which plugins each role needs, and which plugins Codex gets.
        [".claude-plugin", "marketplace.json"] | [".agents", "plugins", "marketplace.json"] => true,
        // The Plugins screen shows what each mod holds.
        ["mods", _, ".claude-plugin", "plugin.json"] | ["mods", _, "hooks", "hooks.json"] => true,
        ["agents", ..] => true,
        _ => false,
    }
}

/// The paths under roles/, tools/, agents/, and mods/, and both marketplaces, each with its text when the screens read it.
pub fn files_json(reference: &str) -> Result<String, String> {
    let scope = [
        "roles",
        "tools",
        "agents",
        "mods",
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
    Ok(json!({ "ref": reference, "files": files }).to_string())
}

/// Read many blobs with one git process. The texts come back in the order of the paths.
fn cat_files(reference: &str, paths: &[&String]) -> Result<Vec<Option<String>>, String> {
    let mut child = Command::new("git")
        .arg("-C")
        .arg(root()?)
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot run git: {e}"))?;
    let prefix = prefix_at(reference)?;
    let input: String = paths
        .iter()
        .map(|p| format!("{reference}:{}\n", to_repo(p, prefix)))
        .collect();
    let mut stdin = child.stdin.take().expect("stdin is piped");
    // git writes while it reads, so a second thread feeds stdin to keep both pipes moving.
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

// --- History --------------------------------------------------------------

/// The latest commits on a branch that change roles/ or agents/, with the roles and skills that each touches.
pub fn changes_json(reference: &str) -> Result<String, String> {
    // A home with no git has no history.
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
        "stack/roles",
        "stack/agents",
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

/// A short name for the part of the stack that a path is in, such as "engineering/grilling" or "agents".
fn part_of(path: &str) -> String {
    let parts: Vec<&str> = path.split('/').collect();
    match parts.as_slice() {
        ["roles", role, "skills", skill, ..] => format!("{role}/{skill}"),
        ["roles", role, ..] => (*role).to_string(),
        [first, ..] => (*first).to_string(),
        [] => String::new(),
    }
}

/// The main clone of a git worktree: the folder that holds its .git folder. None for any other folder.
/// A worktree is part of its main project, so the links and the project list use the main clone.
/// It reads only files, so a long list of projects costs no git command.
pub fn main_clone(dir: &Path) -> Option<PathBuf> {
    let text = fs::read_to_string(dir.join(".git")).ok()?;
    let git_dir = dir.join(text.strip_prefix("gitdir:")?.trim());
    let common = git_dir.join(fs::read_to_string(git_dir.join("commondir")).ok()?.trim());
    let common = fs::canonicalize(common).ok()?;
    if common.file_name()? != ".git" {
        return None;
    }
    common.parent().map(Path::to_path_buf)
}

// --- bin/whystack ---------------------------------------------------------

/// Runs the whystack command with these arguments and no terminal. It returns {"ok","output"}.
pub fn whystack(args: &[&str]) -> Result<String, String> {
    whystack_held(&lock_for(args)?, args)
}

/// The lock that whystack with these arguments needs: the lock of the stack for a writer, else this process only.
pub fn lock_for(args: &[&str]) -> Result<RunLock, String> {
    if args.first().is_some_and(|a| WRITERS.contains(a)) {
        stack_writer()
    } else {
        Ok(one_at_a_time())
    }
}

/// whystack, but this copy of the command, such as the one in another clone.
pub fn whystack_with(cli: &Path, args: &[&str]) -> Result<String, String> {
    run_cli(&stack_writer()?, cli, args)
}

/// whystack, for a caller that already holds the lock of the stack.
pub fn whystack_held(held: &RunLock, args: &[&str]) -> Result<String, String> {
    run_cli(held, &crate::setup::cli(), args)
}

fn run_cli(held: &RunLock, cli: &Path, args: &[&str]) -> Result<String, String> {
    let out = run_out(held, cli, args)?;
    let mut output = String::from_utf8_lossy(&out.stdout).into_owned();
    output.push_str(&String::from_utf8_lossy(&out.stderr));
    Ok(json!({ "ok": out.status.success(), "output": output.trim_end() }).to_string())
}

/// whystack, with stdout and stderr apart: (ok, stdout, stderr), for a caller that already holds the lock of the stack.
/// A dry run prints its data on stdout and its messages on stderr.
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

/// `bin/whystack check` reads files and makes no change.
pub fn check_json() -> Result<String, String> {
    whystack(&["check"])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn main_clone_finds_the_clone_of_a_worktree() {
        let dir = std::env::temp_dir().join(format!("whystack-wt-{}", std::process::id()));
        let (main, tree) = (dir.join("main"), dir.join("tree"));
        let git_dir = main.join(".git/worktrees/tree");
        fs::create_dir_all(&git_dir).unwrap();
        fs::create_dir_all(&tree).unwrap();
        fs::write(git_dir.join("commondir"), "../..\n").unwrap();
        fs::write(
            tree.join(".git"),
            format!("gitdir: {}\n", git_dir.display()),
        )
        .unwrap();

        assert_eq!(main_clone(&tree), Some(fs::canonicalize(&main).unwrap()));
        assert_eq!(main_clone(&main), None);
        // A submodule also has a .git file, but its git folder has no commondir.
        fs::remove_file(git_dir.join("commondir")).unwrap();
        assert_eq!(main_clone(&tree), None);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn knows_the_commands_that_write() {
        assert!(WRITERS.contains(&"deps") && WRITERS.contains(&"mode"));
        assert!(!WRITERS.contains(&"check") && !WRITERS.contains(&"status"));
    }

    #[test]
    fn maps_paths_in_both_layouts() {
        assert_eq!(
            to_repo("roles/core/plugin.json", "stack/"),
            "stack/roles/core/plugin.json"
        );
        assert_eq!(
            to_repo("roles/core/plugin.json", ""),
            "roles/core/plugin.json"
        );
        assert_eq!(
            to_repo(".claude-plugin/marketplace.json", "stack/"),
            ".claude-plugin/marketplace.json"
        );
        assert_eq!(
            to_page("stack/roles/core/plugin.json").as_deref(),
            Some("roles/core/plugin.json")
        );
        assert_eq!(
            to_page("roles/core/plugin.json").as_deref(),
            Some("roles/core/plugin.json")
        );
        assert_eq!(
            to_page(".claude-plugin/marketplace.json").as_deref(),
            Some(".claude-plugin/marketplace.json")
        );
        assert_eq!(to_page("app/ui/src/main.rs"), None);
    }
}
