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

pub fn one_at_a_time() -> MutexGuard<'static, ()> {
    RUN.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn run_git(args: &[&str], ok_codes: &[i32]) -> Result<Vec<u8>, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(root()?)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cannot run git: {e}"))?;
    if !out
        .status
        .code()
        .is_some_and(|code| ok_codes.contains(&code))
    {
        return Err(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(out.stdout)
}

pub fn git(args: &[&str]) -> Result<Vec<u8>, String> {
    run_git(args, &[0])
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

fn branches() -> Result<Vec<String>, String> {
    Ok(lines(&git(&[
        "for-each-ref",
        "refs/heads",
        "--format=%(refname:short)",
    ])?))
}

pub fn current_branch() -> Result<String, String> {
    Ok(lines(&git(&["branch", "--show-current"])?)
        .pop()
        .unwrap_or_default())
}

/// True for the working tree and for each local branch. Only these names reach git.
pub fn is_known(reference: &str) -> Result<bool, String> {
    Ok(reference == WORKTREE || branches()?.iter().any(|b| b == reference))
}

pub fn refs_json() -> Result<String, String> {
    Ok(json!({ "current": current_branch()?, "branches": branches()? }).to_string())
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

/// The repo paths of a page path in both layouts, so a diff or a log spans the split.
fn both_layouts(path: &str) -> Vec<String> {
    if is_top(path) {
        vec![path.to_string()]
    } else {
        vec![path.to_string(), format!("stack/{path}")]
    }
}

fn to_repo(path: &str, prefix: &str) -> String {
    match path.strip_prefix(":(literal)") {
        Some(rest) => format!(":(literal){}", to_repo(rest, prefix)),
        None if is_top(path) => path.to_string(),
        None => format!("{prefix}{path}"),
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

/// A path from `bin/whystack`, which names paths from the top of the repo, as the page names it.
pub fn page_path(path: &str) -> String {
    to_page(path).unwrap_or_else(|| path.to_string())
}

/// A symlink in the repo can point out of it, so the page reads plain files only.
fn is_plain_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_file())
}

/// Every file at a reference under these paths. The working tree adds new files that git does not ignore.
fn paths(reference: &str, scope: &[&str]) -> Result<Vec<String>, String> {
    let prefix = prefix_at(reference)?;
    let scope: Vec<String> = scope.iter().map(|s| to_repo(s, prefix)).collect();
    let scope: Vec<&str> = scope.iter().map(String::as_str).collect();
    let list = if reference == WORKTREE {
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
            .filter(|path| is_plain_file(&root.join(path)))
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
                fs::read(root.join(to_repo(path, prefix)))
                    .ok()
                    .and_then(to_text)
            })
            .collect());
    }
    cat_files(reference, paths)
}

/// The files at a reference that `keep` picks, each with its text.
pub fn read_files(
    reference: &str,
    scope: &[&str],
    keep: impl Fn(&str) -> bool,
) -> Result<Vec<(String, Option<String>)>, String> {
    let all = paths(reference, scope)?;
    let picked: Vec<&String> = all
        .iter()
        .filter(|path| keep(path) && !path.contains('\n'))
        .collect();
    let read = texts(reference, &picked)?;
    Ok(picked.into_iter().cloned().zip(read).collect())
}

/// The Stack screens read these files. Of all other files under roles/, tools/, and agents/, they need only the name.
fn wanted(path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    match parts.as_slice() {
        ["roles" | "tools", _, "plugin.json" | "mcp.json"] => true,
        ["roles", _, "config", name] => name.ends_with(".toml"),
        ["roles" | "tools", _, "skills", _, "SKILL.md"] => true,
        ["roles" | "tools", _, "skills", _, "agents", "openai.yaml"] => true,
        // The marketplace says which tools each role uses.
        [".claude-plugin", "marketplace.json"] => true,
        ["agents", ..] => true,
        _ => false,
    }
}

/// The paths under roles/, tools/, and agents/, and the Claude marketplace, each with its text when the screens read it.
pub fn files_json(reference: &str) -> Result<String, String> {
    let scope = [
        "roles",
        "tools",
        "agents",
        ".claude-plugin/marketplace.json",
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

/// One file of the repo, by its path at a reference. Only paths that git lists for that reference are read.
pub fn file_json(reference: &str, path: &str) -> Result<String, String> {
    let outside =
        path.is_empty() || path.starts_with('/') || path.split('/').any(|part| part == "..");
    if outside {
        return Err(format!("no file {path} in {reference}"));
    }
    let literal = format!(":(literal){path}");
    if !paths(reference, &[&literal])?.iter().any(|p| p == path) {
        return Err(format!("no file {path} in {reference}"));
    }
    let owned = path.to_string();
    let text = texts(reference, &[&owned])?.pop().flatten();
    Ok(json!({ "ref": reference, "path": path, "text": text }).to_string())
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

// --- Diff of two references ---------------------------------------------

/// The changes from `base` to the working tree, with new files that git does not track yet.
fn worktree_changes(base: &str) -> Result<Vec<(char, String)>, String> {
    let mut changes = name_status(&git(&[
        "diff",
        "--name-status",
        "-z",
        "--no-renames",
        base,
    ])?);
    for path in split_z(&git(&["ls-files", "-z", "--others", "--exclude-standard"])?) {
        changes.push(('A', path));
    }
    Ok(changes)
}

fn name_status(bytes: &[u8]) -> Vec<(char, String)> {
    split_z(bytes)
        .chunks(2)
        .filter_map(|pair| match pair {
            [status, path] => Some((status.chars().next().unwrap_or('M'), path.clone())),
            _ => None,
        })
        .collect()
}

/// Each changed path from `from` to `to`, as A (added), D (deleted), or M (changed).
fn changes(from: &str, to: &str) -> Result<Vec<(char, String)>, String> {
    let list = if from == to {
        Vec::new()
    } else if to == WORKTREE {
        worktree_changes(from)?
    } else if from == WORKTREE {
        worktree_changes(to)?
            .into_iter()
            .map(|(status, path)| {
                let flipped = match status {
                    'A' => 'D',
                    'D' => 'A',
                    other => other,
                };
                (flipped, path)
            })
            .collect()
    } else {
        name_status(&git(&[
            "diff",
            "--name-status",
            "-z",
            "--no-renames",
            from,
            to,
        ])?)
    };
    let mut list: Vec<(char, String)> = list
        .into_iter()
        .filter_map(|(status, path)| Some((status, to_page(&path)?)))
        .collect();
    list.sort_by(|a, b| a.1.cmp(&b.1));
    list.dedup_by(|a, b| a.1 == b.1);
    Ok(list)
}

pub fn diff_json(from: &str, to: &str) -> Result<String, String> {
    let files: Vec<Value> = changes(from, to)?
        .into_iter()
        .map(|(status, path)| json!({ "path": path, "status": status.to_string() }))
        .collect();
    Ok(json!({ "from": from, "to": to, "files": files }).to_string())
}

/// The unified diff of one changed path. Only paths in the list of changes reach git.
pub fn diff_file_json(from: &str, to: &str, path: &str) -> Result<String, String> {
    let (status, _) = changes(from, to)?
        .into_iter()
        .find(|(_, p)| p == path)
        .ok_or_else(|| format!("{path} did not change"))?;
    let in_repo = to_repo(path, prefix_at(WORKTREE)?);
    let literal = format!(":(literal){in_repo}");
    let specs: Vec<String> = both_layouts(path)
        .iter()
        .map(|p| format!(":(literal){p}"))
        .collect();
    let untracked = from != to
        && (from == WORKTREE || to == WORKTREE)
        && git(&["ls-files", "-z", "--", &literal])?.is_empty()
        && root()?.join(&in_repo).is_file();
    let diff = if untracked {
        // git diff --no-index exits 1 when the files differ, which is always the case here.
        let full = root()?.join(&in_repo).display().to_string();
        let (old, new) = if to == WORKTREE {
            ("/dev/null", full.as_str())
        } else {
            (full.as_str(), "/dev/null")
        };
        run_git(&["diff", "--no-index", "--", old, new], &[0, 1])?
    } else {
        let mut args = vec!["diff", "--no-renames"];
        match (from == WORKTREE, to == WORKTREE) {
            (false, true) => args.push(from),
            (true, false) => args.extend(["-R", to]),
            _ => args.extend([from, to]),
        }
        args.push("--");
        args.extend(specs.iter().map(String::as_str));
        git(&args)?
    };
    let mut text = String::from_utf8_lossy(&diff).into_owned();
    if untracked {
        // --no-index names the full path on this computer. The page shows the repo path instead.
        text = text.replace(&root()?.join(&in_repo).display().to_string(), path);
    }
    Ok(json!({ "path": path, "status": status.to_string(), "diff": text }).to_string())
}

// --- History --------------------------------------------------------------

/// The latest commits on a branch that change roles/ or agents/, with the roles and skills that each touches.
pub fn changes_json(reference: &str) -> Result<String, String> {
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

// --- bin/whystack ---------------------------------------------------------

/// The whystack command: app/bin/whystack in the whystack repo, else the one on PATH.
pub fn whystack_bin() -> Result<PathBuf, String> {
    let own = root()?.join("app/bin/whystack");
    Ok(if own.is_file() {
        own
    } else {
        PathBuf::from("whystack")
    })
}

/// Runs the whystack command with these arguments and no terminal. It returns {"ok","output"}.
pub fn whystack(args: &[&str]) -> Result<String, String> {
    let _one = one_at_a_time();
    let root = root()?;
    let out = Command::new(whystack_bin()?)
        .args(args)
        .current_dir(&root)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cannot run whystack: {e}"))?;
    let mut output = String::from_utf8_lossy(&out.stdout).into_owned();
    output.push_str(&String::from_utf8_lossy(&out.stderr));
    Ok(json!({ "ok": out.status.success(), "output": output.trim_end() }).to_string())
}

/// `bin/whystack check` reads files and makes no change.
pub fn check_json() -> Result<String, String> {
    whystack(&["check"])
}

#[cfg(test)]
mod tests {
    use super::*;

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
            to_repo(":(literal)agents/AGENTS.md", "stack/"),
            ":(literal)stack/agents/AGENTS.md"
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
        assert_eq!(page_path("README.md"), "README.md");
    }
}
