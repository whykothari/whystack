//! Read the whystack repo through git, at the working tree or at a branch.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::thread;

pub const WORKTREE: &str = "worktree";
const MAX_TEXT: usize = 256 * 1024;

// Two pages can ask at once. One run at a time keeps the machine calm, and each page still gets a full result.
static CHECK: Mutex<()> = Mutex::new(());

fn root() -> PathBuf {
    // The crate lives in ui/, so the repo root is one level up from it.
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("ui/ has a parent folder")
        .to_path_buf()
}

fn git(args: &[&str]) -> Result<Vec<u8>, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(root())
        .args(args)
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

fn lines(bytes: &[u8]) -> Vec<String> {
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

/// True for the working tree and for each local branch. Only these names reach git.
pub fn is_known(reference: &str) -> Result<bool, String> {
    Ok(reference == WORKTREE || branches()?.iter().any(|b| b == reference))
}

pub fn refs_json() -> Result<String, String> {
    let current = lines(&git(&["branch", "--show-current"])?)
        .pop()
        .unwrap_or_default();
    let list: Vec<String> = branches()?.iter().map(|b| json_str(b)).collect();
    Ok(format!(
        "{{\"current\":{},\"branches\":[{}]}}",
        json_str(&current),
        list.join(",")
    ))
}

/// The Stack screens read these files. Of all other files under roles/ and agents/, they need only the name.
fn wanted(path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    match parts.as_slice() {
        ["roles", _, "plugin.json" | "mcp.json"] => true,
        ["roles", _, "config", name] => name.ends_with(".toml"),
        ["roles", _, "skills", _, "SKILL.md"] => true,
        ["roles", _, "skills", _, "agents", "openai.yaml"] => true,
        ["agents", ..] => true,
        _ => false,
    }
}

fn to_text(bytes: Vec<u8>) -> Option<String> {
    if bytes.len() > MAX_TEXT {
        return None;
    }
    String::from_utf8(bytes).ok()
}

/// The paths under roles/ and agents/, each with its text when the screens read it.
pub fn files_json(reference: &str) -> Result<String, String> {
    let files = if reference == WORKTREE {
        worktree_files()?
    } else {
        branch_files(reference)?
    };
    let items: Vec<String> = files
        .iter()
        .map(|(path, text)| {
            let text = text.as_deref().map_or("null".to_string(), json_str);
            format!("{{\"path\":{},\"text\":{text}}}", json_str(path))
        })
        .collect();
    Ok(format!(
        "{{\"ref\":{},\"files\":[{}]}}",
        json_str(reference),
        items.join(",")
    ))
}

fn worktree_files() -> Result<Vec<(String, Option<String>)>, String> {
    // --others adds new files that are not ignored yet, so the working tree shows uncommitted work too.
    let mut paths = split_z(&git(&[
        "ls-files",
        "-z",
        "--cached",
        "--others",
        "--exclude-standard",
        "--",
        "roles",
        "agents",
    ])?);
    paths.sort();
    paths.dedup();
    let root = root();
    Ok(paths
        .into_iter()
        .filter(|path| root.join(path).is_file())
        .map(|path| {
            let text = if wanted(&path) {
                fs::read(root.join(&path)).ok().and_then(to_text)
            } else {
                None
            };
            (path, text)
        })
        .collect())
}

fn branch_files(reference: &str) -> Result<Vec<(String, Option<String>)>, String> {
    let paths = split_z(&git(&[
        "ls-tree",
        "-r",
        "-z",
        "--name-only",
        reference,
        "--",
        "roles",
        "agents",
    ])?);
    let read: Vec<&String> = paths
        .iter()
        .filter(|path| wanted(path) && !path.contains('\n'))
        .collect();
    let mut texts = cat_files(reference, &read)?.into_iter();
    Ok(paths
        .iter()
        .map(|path| {
            let text = if read.contains(&path) {
                texts.next().flatten()
            } else {
                None
            };
            (path.clone(), text)
        })
        .collect())
}

/// Read many blobs with one git process. The texts come back in the order of the paths.
fn cat_files(reference: &str, paths: &[&String]) -> Result<Vec<Option<String>>, String> {
    let mut child = Command::new("git")
        .arg("-C")
        .arg(root())
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot run git: {e}"))?;
    let input: String = paths.iter().map(|p| format!("{reference}:{p}\n")).collect();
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

/// Runs `bin/whystack check` on the working tree. It reads files and makes no change.
pub fn check_json() -> Result<String, String> {
    let _one_at_a_time = CHECK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let out = Command::new(root().join("bin/whystack"))
        .arg("check")
        .current_dir(root())
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cannot run bin/whystack check: {e}"))?;
    let mut output = String::from_utf8_lossy(&out.stdout).into_owned();
    output.push_str(&String::from_utf8_lossy(&out.stderr));
    Ok(format!(
        "{{\"ok\":{},\"output\":{}}}",
        out.status.success(),
        json_str(output.trim_end())
    ))
}

pub fn json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
