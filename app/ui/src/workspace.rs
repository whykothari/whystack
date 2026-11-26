//! Workspaces: folders that hold projects. The page lists the projects in each, and shows only the agentic setup of a project.
//! The list of workspaces is in ~/.whystack/state/workspaces, else ~/.config/whystack/workspaces, one path per line. It stays on this computer.

use crate::mac::project_dir;
use crate::setup::{home, short};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

/// Files at the top of a project that hold agent setup.
const TOP_FILES: [&str; 10] = [
    "AGENTS.md",
    "AGENTS.override.md",
    "CLAUDE.md",
    "CLAUDE.local.md",
    "GEMINI.md",
    ".mcp.json",
    ".cursorrules",
    ".windsurfrules",
    "opencode.json",
    ".github/copilot-instructions.md",
];

/// Folders of a project that hold agent setup. The page lists every file in them.
const SETUP_DIRS: [&str; 10] = [
    // .whystack holds config.toml: the mode of the repo and its own changes to the mode.
    ".whystack",
    ".claude",
    ".codex",
    ".agents",
    ".cursor",
    ".gemini",
    ".opencode",
    ".windsurf",
    ".github/instructions",
    ".github/prompts",
];

/// Folders inside a setup folder that hold data or whole checkouts, not setup.
const SKIP: [&str; 6] = [
    "node_modules",
    ".git",
    "sessions",
    "projects",
    "cache",
    "worktrees",
];

/// The agent instruction files that a big repo can also keep in a subfolder.
const NESTED: [&str; 3] = ["AGENTS.md", "CLAUDE.md", "GEMINI.md"];

const MAX_FILES: usize = 400;
const MAX_DEPTH: usize = 5;
// The most parts a listed or writable path has: a file in the deepest folder that a walk reads.
// The walks and the write check share it, so the page can open each file that it makes.
const MAX_PARTS: usize = MAX_DEPTH + 1;
const MAX_TEXT: u64 = 256 * 1024;

/// The list of workspaces: folders that hold projects.
const WORKSPACES: &str = "workspaces";
/// The list of projects that you added one by one, outside a workspace or in one.
const ADDED: &str = "projects";

/// A list file: `name` is WORKSPACES or ADDED. bin/whystack reads the same files.
fn list_file(name: &str) -> Result<PathBuf, String> {
    // In the whystack home, the list is a machine file in state/.
    if crate::setup::in_home() {
        return Ok(crate::mac::state_dir()?.join(name));
    }
    Ok(home()
        .ok_or("cannot find your home folder")?
        .join(".config/whystack")
        .join(name))
}

fn expand(path: &str) -> Result<PathBuf, String> {
    let path = path.trim();
    let full = match path.strip_prefix('~') {
        Some(rest) => home()
            .ok_or("cannot find your home folder")?
            .join(rest.trim_start_matches('/')),
        None => PathBuf::from(path),
    };
    if !full.is_absolute() {
        return Err(format!("{path} is not a full path; start it with / or ~"));
    }
    Ok(full)
}

/// The saved list as text. Only a missing list starts empty. Any other read error stops the request, so a change
/// never saves a short list over one that the page could not read.
fn list_text(name: &str) -> Result<String, String> {
    match fs::read_to_string(list_file(name)?) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(format!("cannot read the list of {name}: {e}")),
    }
}

/// The workspaces in the list, and the lines that are no full path, such as a path that you typed by hand.
/// A change writes those lines back as they are, so it never drops a line that the page cannot read.
fn parse(text: &str) -> (Vec<PathBuf>, Vec<String>) {
    let (mut list, mut kept) = (Vec::new(), Vec::new());
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        match expand(line) {
            Ok(path) => list.push(path),
            Err(_) => kept.push(line.to_string()),
        }
    }
    (list, kept)
}

/// The saved workspaces that the page can read.
fn saved() -> Result<Vec<PathBuf>, String> {
    Ok(parse(&list_text(WORKSPACES)?).0)
}

/// The projects that you added one by one.
fn added() -> Result<Vec<PathBuf>, String> {
    Ok(parse(&list_text(ADDED)?).0)
}

/// The text of the list: the workspaces, then the kept lines.
fn joined(list: &[PathBuf], kept: &[String]) -> String {
    list.iter()
        .map(|p| short(p))
        .chain(kept.iter().cloned())
        .map(|l| format!("{l}\n"))
        .collect()
}

fn store(name: &str, list: &[PathBuf], kept: &[String]) -> Result<(), String> {
    let file = list_file(name)?;
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("cannot make {}: {e}", dir.display()))?;
    }
    crate::atomic::write(&file, joined(list, kept), None)
        .map_err(|e| format!("cannot write {}: {e}", file.display()))
}

fn is_empty_dir(dir: &Path) -> bool {
    fs::read_dir(dir).is_ok_and(|mut entries| entries.next().is_none())
}

fn is_dir_not_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
}

/// The agent setup markers that a project has, such as "AGENTS.md" or ".claude".
fn markers(dir: &Path) -> Vec<&'static str> {
    TOP_FILES
        .iter()
        .filter(|f| dir.join(f).is_file())
        .chain(SETUP_DIRS.iter().filter(|d| is_dir_not_link(&dir.join(d))))
        .copied()
        .collect()
}

/// The folders right inside a folder, sorted, with no hidden folder, link, or worktree.
fn subdirs(dir: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| is_dir_not_link(p))
        // A worktree is part of its main project, so it gets no row of its own.
        .filter(|p| crate::repo::main_clone(p).is_none())
        .filter(|p| {
            !p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with('.'))
        })
        .collect();
    dirs.sort();
    dirs
}

/// A sub-project is a git repo right inside a project that is no git repo. Nothing else counts, and only that one
/// level, so the page never walks a whole tree. bin/whystack keeps the same rule in workspace_top.
fn is_sub_project(project: &Path, dir: &Path) -> bool {
    !project.join(".git").exists() && dir.join(".git").exists()
}

fn project_row(dir: &Path, name: String) -> Value {
    json!({
        "name": name,
        "dir": short(dir),
        "git": dir.join(".git").exists(),
        "setup": markers(dir),
    })
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// A project and its sub-projects, the project first.
fn with_sub_projects(dir: &Path) -> Vec<Value> {
    let mut rows = vec![project_row(dir, file_name(dir))];
    for inner in subdirs(dir).into_iter().filter(|d| is_sub_project(dir, d)) {
        rows.push(project_row(
            &inner,
            format!("{}/{}", file_name(dir), file_name(&inner)),
        ));
    }
    rows
}

/// The projects in a workspace: each folder right inside it, with git or without, and the sub-projects of each.
fn projects_in(workspace: &Path) -> Vec<Value> {
    subdirs(workspace)
        .iter()
        .flat_map(|dir| with_sub_projects(dir))
        .collect()
}

pub fn workspaces_json() -> Result<String, String> {
    let list: Vec<Value> = saved()?
        .iter()
        .map(|w| {
            json!({
                "path": short(w),
                "exists": w.is_dir(),
                "projects": projects_in(w),
            })
        })
        .collect();
    let projects: Vec<Value> = added()?
        .iter()
        .map(|p| {
            json!({
                "path": short(p),
                "exists": p.is_dir(),
                "projects": if p.is_dir() { with_sub_projects(p) } else { Vec::new() },
            })
        })
        .collect();
    // picker: the page can open the Mac folder dialog through choose_json, so it shows a button and no text box.
    Ok(
        json!({ "workspaces": list, "added": projects, "picker": cfg!(target_os = "macos") })
            .to_string(),
    )
}

fn path_of(body: &str) -> Result<PathBuf, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    expand(value["path"].as_str().ok_or("path is missing")?)
}

/// Held by each change to the list of workspaces, from its read to its write, so two changes at once cannot
/// drop each other.
static LIST: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn list_lock() -> std::sync::MutexGuard<'static, ()> {
    LIST.lock().unwrap_or_else(|p| p.into_inner())
}

pub fn add_json(body: &str) -> Result<String, String> {
    add_to(WORKSPACES, body)
}

pub fn remove_json(body: &str) -> Result<String, String> {
    remove_from(WORKSPACES, body)
}

/// Adds one project folder, with git or without.
pub fn add_project_json(body: &str) -> Result<String, String> {
    add_to(ADDED, body)
}

pub fn remove_project_json(body: &str) -> Result<String, String> {
    remove_from(ADDED, body)
}

fn add_to(name: &str, body: &str) -> Result<String, String> {
    let path = path_of(body)?;
    let _lock = list_lock();
    if !path.is_dir() {
        return Err(format!("{} is not a folder", short(&path)));
    }
    let path = fs::canonicalize(&path).map_err(|e| e.to_string())?;
    // The home folder holds the config of the whole computer, so it is no workspace and no project.
    let home_real = home().and_then(|h| fs::canonicalize(h).ok());
    if name == ADDED && home_real.as_ref().is_some_and(|h| h.starts_with(&path)) {
        return Err("pick a project folder, not your home folder or a folder above it".to_string());
    }
    if name == WORKSPACES && home_real.as_ref() == Some(&path) {
        return Err("pick a folder that holds projects, not your home folder".to_string());
    }
    let (mut list, kept) = parse(&list_text(name)?);
    if !list.contains(&path) {
        list.push(path);
        store(name, &list, &kept)?;
    }
    workspaces_json()
}

/// Seconds that the folder dialog stays open. After that the server closes it, and nothing changes.
const CHOOSE_SECONDS: u64 = 600;
/// Seconds that a ready dialog helper waits for a click. After that the server stops it.
const READY_SECONDS: u64 = 300;
/// True while a folder dialog is open, so one request shows one dialog and no program can open dialog after dialog.
static CHOOSING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// The dialog helper that is ready for the next click, if any.
static READY: std::sync::Mutex<Option<std::process::Child>> = std::sync::Mutex::new(None);

/// The Mac folder dialog, in JavaScript for Automation. A new osascript takes seconds to load AppKit and to
/// connect to the screen, so the helper does that first, without a window and without taking the focus. Then it
/// waits for one line on stdin. On that line it shows the dialog at once. It prints the path, or nothing on
/// Cancel. An empty read means the server stopped or gave up, and the helper ends.
const FOLDER_DIALOG: &str = r#"ObjC.import("Cocoa");
function run() {
  const app = $.NSApplication.sharedApplication;
  app.setActivationPolicy($.NSApplicationActivationPolicyAccessory);
  const panel = $.NSOpenPanel.openPanel;
  panel.canChooseFiles = false;
  panel.canChooseDirectories = true;
  panel.allowsMultipleSelection = false;
  panel.message = "Pick the folder that holds your projects.";
  panel.prompt = "Add workspace";
  panel.directoryURL = $.NSURL.fileURLWithPath($.NSHomeDirectory());
  if ($.NSFileHandle.fileHandleWithStandardInput.availableData.length == 0) return "";
  app.activateIgnoringOtherApps(true);
  panel.level = $.NSFloatingWindowLevel;
  return panel.runModal == $.NSModalResponseOK ? ObjC.unwrap(panel.URL.path) : "";
}"#;

fn ready_lock() -> std::sync::MutexGuard<'static, Option<std::process::Child>> {
    READY.lock().unwrap_or_else(|p| p.into_inner())
}

fn spawn_helper() -> Result<std::process::Child, String> {
    use std::process::{Command, Stdio};
    Command::new(crate::pair::OSASCRIPT)
        .args(["-l", "JavaScript", "-e", FOLDER_DIALOG])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot open the folder dialog: {e}"))
}

/// Starts a dialog helper for the next click, when none is ready. The page asks for one when it shows the
/// Choose folder button. A helper that gets no click in READY_SECONDS stops, so at most one waits at a time.
pub fn ready_json() -> Result<String, String> {
    if !cfg!(target_os = "macos") {
        return Ok(json!({ "ready": false }).to_string());
    }
    let mut ready = ready_lock();
    if let Some(child) = ready.as_mut()
        && matches!(child.try_wait(), Ok(None))
    {
        return Ok(json!({ "ready": true }).to_string());
    }
    let child = spawn_helper()?;
    let pid = child.id();
    *ready = Some(child);
    drop(ready);
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(READY_SECONDS));
        let mut ready = ready_lock();
        if ready.as_ref().is_some_and(|c| c.id() == pid)
            && let Some(mut child) = ready.take()
        {
            let _ = child.kill();
            let _ = child.wait();
        }
    });
    Ok(json!({ "ready": true }).to_string())
}

/// Opens the Mac folder dialog and adds the folder that the person picks as a workspace. Cancel adds nothing and
/// gives {"cancelled": true}. Only a person at the Mac can pick, so a program that calls this cannot add a folder.
pub fn choose_json() -> Result<String, String> {
    use std::sync::atomic::Ordering;
    if !cfg!(target_os = "macos") {
        return Err(
            "This computer can’t show a folder dialog. Type the path of the folder.".into(),
        );
    }
    if CHOOSING.swap(true, Ordering::SeqCst) {
        return Err("A folder dialog is open on your Mac already.".into());
    }
    let picked = folder_dialog();
    CHOOSING.store(false, Ordering::SeqCst);
    let path = picked?;
    if path.is_empty() {
        return Ok(json!({ "cancelled": true }).to_string());
    }
    add_json(&json!({ "path": path }).to_string())
}

fn folder_dialog() -> Result<String, String> {
    use std::io::{Read, Write};
    use std::time::{Duration, Instant};
    // The ready helper, if it still runs. Else a new one: the dialog then shows after the slow start.
    let ready = ready_lock().take().and_then(|mut c| match c.try_wait() {
        Ok(None) => Some(c),
        _ => None,
    });
    let mut child = match ready {
        Some(child) => child,
        None => spawn_helper()?,
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(b"open\n");
    }
    let until = Instant::now() + Duration::from_secs(CHOOSE_SECONDS);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let (mut out, mut err) = (String::new(), String::new());
                if let Some(mut s) = child.stdout.take() {
                    let _ = s.read_to_string(&mut out);
                }
                if let Some(mut s) = child.stderr.take() {
                    let _ = s.read_to_string(&mut err);
                }
                if !status.success() {
                    return Err(format!("the folder dialog failed: {}", err.trim()));
                }
                // osascript ends its output with a newline. A path can end with a space, so only the newline goes.
                return Ok(out.strip_suffix('\n').unwrap_or(&out).to_string());
            }
            Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Ok(String::new());
            }
        }
    }
}

fn remove_from(name: &str, body: &str) -> Result<String, String> {
    let path = path_of(body)?;
    let _lock = list_lock();
    let (mut list, kept) = parse(&list_text(name)?);
    drop_folder(&mut list, &path);
    store(name, &list, &kept)?;
    workspaces_json()
}

/// Takes one folder out of the list. Two folders are the same when their saved paths are, or when both are on
/// this computer at one place. A folder that is gone has no real path, and two such folders are not the same.
fn drop_folder(list: &mut Vec<PathBuf>, path: &Path) {
    let real = fs::canonicalize(path).ok();
    list.retain(|p| p != path && (real.is_none() || fs::canonicalize(p).ok() != real));
}

/// A project folder that the page may read: a project of `whystack mode`, or a listed project.
pub(crate) fn allowed(dir: &str) -> Result<PathBuf, String> {
    project_dir(dir).or_else(|_| workspace_project(dir))
}

/// A listed project, with git or without: a folder right inside a workspace, a project that you added, or a
/// sub-project right inside either. `whystack mode` can give it its first mode, before whystack knows it.
pub(crate) fn workspace_project(dir: &str) -> Result<PathBuf, String> {
    let full =
        fs::canonicalize(expand(dir)?).map_err(|_| format!("{dir} is not on this computer"))?;
    let real = |list: Vec<PathBuf>| -> Vec<PathBuf> {
        list.iter()
            .filter_map(|p| fs::canonicalize(p).ok())
            .collect()
    };
    if is_listed(&full, &real(saved().unwrap_or_default()), &real(added()?)) {
        Ok(full)
    } else {
        Err(format!("{dir} is not a listed project"))
    }
}

/// True when `dir` is a folder right inside one of `workspaces`, one of `projects`, or a sub-project right inside
/// either. All paths are real paths.
fn is_listed(dir: &Path, workspaces: &[PathBuf], projects: &[PathBuf]) -> bool {
    let is_project = |d: &Path| {
        workspaces.iter().any(|w| d.parent() == Some(w.as_path()))
            || projects.iter().any(|p| p == d)
    };
    is_project(dir)
        || dir
            .parent()
            .is_some_and(|p| is_project(p) && is_sub_project(p, dir))
}

/// A file name that can hold a secret, such as .env.local, credentials.json, or auth.json, where Codex keeps
/// its sign-in. The explorer never lists or reads it.
fn looks_secret(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    ["credential", "token", "secret", "password", ".env"]
        .iter()
        .any(|word| name.contains(word))
        || name == "auth.json"
        || [".key", ".pem", ".p12"]
            .iter()
            .any(|end| name.ends_with(end))
}

fn walk(root: &Path, dir: &Path, depth: usize, out: &mut Vec<String>) {
    if depth > MAX_DEPTH || out.len() >= MAX_FILES {
        return;
    }
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect();
    entries.sort();
    for path in entries {
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if meta.is_dir() {
            if !SKIP.contains(&name.as_ref()) {
                walk(root, &path, depth + 1, out);
            }
        } else if (meta.is_file() || meta.file_type().is_symlink())
            && name != ".DS_Store"
            && !looks_secret(&name)
            && let Ok(rel) = path.strip_prefix(root)
        {
            out.push(rel.to_string_lossy().into_owned());
        }
        if out.len() >= MAX_FILES {
            return;
        }
    }
}

/// The nested AGENTS.md, CLAUDE.md, and GEMINI.md files under a folder that is not a git repo.
/// Hidden folders and the SKIP folders stay out, so the walk stays short.
fn nested_walk(root: &Path, dir: &Path, depth: usize, out: &mut Vec<String>) {
    if depth > MAX_DEPTH || out.len() >= MAX_FILES {
        return;
    }
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect();
    entries.sort();
    for path in entries {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if is_dir_not_link(&path) {
            if !name.starts_with('.') && !SKIP.contains(&name.as_ref()) {
                nested_walk(root, &path, depth + 1, out);
            }
        } else if dir != root
            && NESTED.contains(&name.as_ref())
            && path.is_file()
            && let Ok(rel) = path.strip_prefix(root)
            && out.len() < MAX_FILES
        {
            out.push(rel.to_string_lossy().into_owned());
        }
    }
}

/// Every agent setup file of a project, as paths from the project folder.
fn setup_files(root: &Path) -> Vec<String> {
    // A folder on the way, such as .github, can be a link out of the project. Nothing is listed through it.
    let mut out: Vec<String> = TOP_FILES
        .iter()
        .filter(|f| root.join(f).is_file() && inside(root, &root.join(f)).is_ok())
        .map(|f| f.to_string())
        .collect();
    for dir in SETUP_DIRS {
        let full = root.join(dir);
        if is_dir_not_link(&full) && inside(root, &full.join("x")).is_ok() {
            // The depth counts the folder parts, so a two-part folder such as .github/prompts stops at the same path length.
            walk(root, &full, dir.split('/').count(), &mut out);
        }
    }
    // A big repo can keep AGENTS.md or CLAUDE.md in a subfolder. git lists them fast and skips ignored folders.
    // A folder that is not a git repo gets a short walk instead, so a nested file that the page made shows in the tree.
    let git = std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args([
            "ls-files",
            "--cached",
            "--others",
            "--exclude-standard",
            "-z",
            "--",
        ])
        .args(NESTED.iter().map(|n| format!(":(glob)**/{n}")))
        .output();
    match git {
        Ok(found) if found.status.success() => {
            for path in String::from_utf8_lossy(&found.stdout).split('\0') {
                let skipped = path.split('/').any(|part| SKIP.contains(&part));
                let deep = path.split('/').count() > MAX_PARTS;
                // git lists a tracked file that was deleted until the next commit, so a file must still exist.
                let gone = fs::symlink_metadata(root.join(path)).is_err();
                if path.contains('/')
                    && !skipped
                    && !deep
                    && !gone
                    && !hidden_nested(path)
                    && out.len() < MAX_FILES
                {
                    out.push(path.to_string());
                }
            }
        }
        _ => nested_walk(root, root, 0, &mut out),
    }
    out.sort();
    out.dedup();
    out
}

pub fn tree_json(dir: &str) -> Result<String, String> {
    let root = allowed(dir)?;
    let files = setup_files(&root);
    Ok(json!({
        "dir": short(&root),
        "files": files,
        "full": files.len() >= MAX_FILES,
    })
    .to_string())
}

/// A nested file in a hidden folder outside the setup folders, such as .devcontainer/AGENTS.md.
/// The walk does not read hidden folders, so the git list and the write check leave these out too.
fn hidden_nested(path: &str) -> bool {
    let mut folders = path.split('/').rev().skip(1);
    folders.any(|part| part.starts_with('.'))
        && !SETUP_DIRS
            .iter()
            .any(|d| path.starts_with(&format!("{d}/")))
}

/// A path where the page may make or change a setup file: a top file, a file in a setup folder, or a nested
/// AGENTS.md, CLAUDE.md, or GEMINI.md. No part may be empty, "." or "..", and no file may look like a secret.
fn writable(path: &str) -> Result<(), String> {
    let parts: Vec<&str> = path.split('/').collect();
    let safe = |part: &&str| {
        !part.is_empty()
            && *part != "."
            && *part != ".."
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
    };
    let name = parts.last().copied().unwrap_or_default();
    let kind = name.rsplit_once('.').map(|(_, k)| k).unwrap_or("");
    let ok = parts.iter().all(safe)
        && parts.len() <= MAX_PARTS
        && !parts.iter().any(|p| SKIP.contains(p))
        && !looks_secret(name)
        && name != ".DS_Store"
        && (TOP_FILES.contains(&path)
            || (NESTED.contains(&name) && !hidden_nested(path))
            || (SETUP_DIRS
                .iter()
                .any(|d| path.starts_with(&format!("{d}/")))
                && crate::edit::TEXT_TYPES.contains(&kind)));
    if ok {
        Ok(())
    } else {
        Err(format!(
            "{path} is not an agent setup file that the page can change. Use a top file such as AGENTS.md, or a text file in .claude, .codex, .agents, or another setup folder."
        ))
    }
}

/// Refuses a link on the way from the project folder to the file, so a write never leaves the project.
pub(crate) fn no_links_between(root: &Path, full: &Path) -> Result<(), String> {
    let rel = full
        .strip_prefix(root)
        .map_err(|_| "the file is not in the project".to_string())?;
    let mut at = root.to_path_buf();
    for part in rel.parent().into_iter().flat_map(Path::components) {
        at.push(part);
        if fs::symlink_metadata(&at).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err(format!(
                "{} is a link, so the page does not write through it",
                short(&at)
            ));
        }
    }
    Ok(())
}

/// Ok when the folder of the file, with each link on the way followed, is in the project.
fn inside(root: &Path, full: &Path) -> Result<(), String> {
    let real_root = fs::canonicalize(root).map_err(|e| e.to_string())?;
    let parent = full.parent().ok_or("the file has no folder")?;
    let real = fs::canonicalize(parent).map_err(|e| e.to_string())?;
    if real.starts_with(&real_root) {
        Ok(())
    } else {
        Err(
            "a folder on its path is a link that leaves the project, so the page does not read it"
                .into(),
        )
    }
}

/// Saves one setup file of a project, or makes a new one when "new" is true. TOML and JSON must parse.
pub fn write_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let dir = value["dir"].as_str().ok_or("dir is missing")?;
    let path = value["path"].as_str().ok_or("path is missing")?.trim();
    let text = value["text"].as_str().ok_or("text is missing")?;
    let new = value["new"].as_bool().unwrap_or(false);
    let root = allowed(dir)?;
    writable(path)?;
    if text.len() > crate::edit::MAX_FILE {
        return Err("the text is too large".to_string());
    }
    let full = root.join(path);
    no_links_between(&root, &full)?;
    match fs::symlink_metadata(&full) {
        Ok(_) if new => return Err(format!("{path} exists already; open it in the list")),
        Ok(meta) if meta.file_type().is_symlink() => {
            return Err(format!("{path} is a link, so the page does not change it"));
        }
        Ok(meta) if meta.is_dir() => return Err(format!("{path} is a folder")),
        Err(_) if !new => return Err(format!("{path} does not exist")),
        _ => {}
    }
    // In a git repo the tree lists nested AGENTS.md, CLAUDE.md, and GEMINI.md through git, which skips ignored
    // paths. A new ignored one would then not show, so the page does not make it. Setup folders are walked instead.
    let name = path.rsplit('/').next().unwrap_or_default();
    let listed_by_git = path.contains('/')
        && NESTED.contains(&name)
        && !SETUP_DIRS
            .iter()
            .any(|d| path.starts_with(&format!("{d}/")));
    if new && listed_by_git && git_ignored(&root, path) {
        return Err(format!(
            "{path} is in a folder that git ignores, so the list cannot show it. Make it in a folder that git keeps."
        ));
    }
    crate::edit::check_syntax(path, text)?;
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("cannot make the folder of {path}: {e}"))?;
    }
    crate::atomic::write(&full, text, None).map_err(|e| format!("cannot write {path}: {e}"))?;
    Ok(json!({ "ok": true, "path": path }).to_string())
}

/// True when git ignores the path in this repo. A folder that is not a git repo ignores nothing.
fn git_ignored(root: &Path, path: &str) -> bool {
    std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["check-ignore", "-q", "--", path])
        .status()
        .is_ok_and(|s| s.success())
}

/// Deletes one setup file of a project. For a link, it deletes the link and not the file that it points to.
pub fn delete_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let dir = value["dir"].as_str().ok_or("dir is missing")?;
    let path = value["path"].as_str().ok_or("path is missing")?;
    let root = allowed(dir)?;
    if !setup_files(&root).iter().any(|p| p == path) {
        return Err(format!("{path} is not an agent setup file of this project"));
    }
    let full = root.join(path);
    no_links_between(&root, &full)?;
    let meta = fs::symlink_metadata(&full).map_err(|e| e.to_string())?;
    if meta.is_dir() {
        return Err(format!("{path} is a folder"));
    }
    fs::remove_file(&full).map_err(|e| format!("cannot delete {path}: {e}"))?;
    // A folder that the delete left empty goes too, so the project does not still show a setup folder.
    let mut dir = full.parent();
    while let Some(folder) = dir.filter(|d| *d != root && is_empty_dir(d)) {
        if fs::remove_dir(folder).is_err() {
            break;
        }
        dir = folder.parent();
    }
    Ok(json!({ "ok": true }).to_string())
}

/// True when git tracks the file, so a delete or an edit can come back from git.
fn tracked(root: &Path, path: &str) -> bool {
    std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["ls-files", "--error-unmatch", "--", path])
        .output()
        .is_ok_and(|out| out.status.success())
}

/// The text of one setup file. Only a path from the setup list reaches the disk.
pub fn file_json(dir: &str, path: &str) -> Result<String, String> {
    let root = allowed(dir)?;
    if !setup_files(&root).iter().any(|p| p == path) {
        return Err(format!("{path} is not an agent setup file of this project"));
    }
    let name = path.rsplit('/').next().unwrap_or(path);
    if looks_secret(name) {
        return Err(format!(
            "{path} can hold a secret, so the page does not read it"
        ));
    }
    let full = root.join(path);
    // A folder on the way can be a link. One that stays in the project is read, but not edited. One that
    // leaves it is not followed at all, so the page shows nothing from outside the project.
    inside(&root, &full).map_err(|e| format!("{path}: {e}"))?;
    let meta = fs::symlink_metadata(&full).map_err(|e| e.to_string())?;
    if meta.file_type().is_symlink() {
        let target = fs::read_link(&full).map_err(|e| e.to_string())?;
        return Ok(json!({ "path": path, "link": target.display().to_string(), "tracked": tracked(&root, path) }).to_string());
    }
    let tracked = tracked(&root, path);
    let editable = writable(path).is_ok() && no_links_between(&root, &full).is_ok();
    if meta.len() > MAX_TEXT {
        return Ok(
            json!({ "path": path, "note": "This file is too large to show.", "tracked": tracked })
                .to_string(),
        );
    }
    let bytes = fs::read(&full).map_err(|e| format!("cannot read {path}: {e}"))?;
    match String::from_utf8(bytes) {
        Ok(text) => Ok(
            json!({ "path": path, "text": text, "tracked": tracked, "editable": editable })
                .to_string(),
        ),
        Err(_) => Ok(
            json!({ "path": path, "note": "This file is binary.", "tracked": tracked }).to_string(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_worktree_is_no_project_of_its_own() {
        let space = std::env::temp_dir().join(format!("whystack-space-{}", std::process::id()));
        let git_dir = space.join("main/.git/worktrees/tree");
        fs::create_dir_all(&git_dir).unwrap();
        fs::create_dir_all(space.join("tree")).unwrap();
        fs::write(git_dir.join("commondir"), "../..\n").unwrap();
        fs::write(
            space.join("tree/.git"),
            format!("gitdir: {}\n", git_dir.display()),
        )
        .unwrap();

        let names: Vec<Value> = projects_in(&space)
            .iter()
            .map(|p| p["name"].clone())
            .collect();
        assert_eq!(names, vec![json!("main")]);
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn a_folder_with_no_git_lists_its_git_repos_one_level_down() {
        let space = std::env::temp_dir().join(format!("whystack-nest-{}", std::process::id()));
        fs::create_dir_all(space.join("notes")).unwrap();
        fs::create_dir_all(space.join("acme/site/.git")).unwrap();
        fs::create_dir_all(space.join("acme/api/.whystack")).unwrap();
        fs::write(
            space.join("acme/api/.whystack/config.toml"),
            "mode = \"x\"\n",
        )
        .unwrap();
        fs::create_dir_all(space.join("acme/docs")).unwrap();
        fs::write(space.join("acme/docs/AGENTS.md"), "# Docs\n").unwrap();
        fs::create_dir_all(space.join("acme/src/lib/.git")).unwrap();
        fs::create_dir_all(space.join("repo/.git")).unwrap();
        fs::create_dir_all(space.join("repo/inner/.git")).unwrap();

        let names: Vec<Value> = projects_in(&space)
            .iter()
            .map(|p| p["name"].clone())
            .collect();
        // Only git counts, one level down, and only in a project that is no git repo.
        assert_eq!(
            names,
            vec![
                json!("acme"),
                json!("acme/site"),
                json!("notes"),
                json!("repo")
            ]
        );
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn a_listed_project_can_get_a_mode() {
        let space = std::env::temp_dir().join(format!("whystack-listed-{}", std::process::id()));
        for dir in [
            "work/notes/docs",
            "work/acme/site/.git",
            "work/acme/site/src",
            "work/repo/.git",
            "work/repo/inner/.git",
            "solo/blog/.git",
            "solo/drafts",
            "other",
        ] {
            fs::create_dir_all(space.join(dir)).unwrap();
        }
        let space = fs::canonicalize(&space).unwrap();
        let workspaces = [space.join("work")];
        let projects = [space.join("solo")];
        let listed = |d: &str| is_listed(&space.join(d), &workspaces, &projects);

        // A folder right inside a workspace, with git or without, and an added project.
        assert!(listed("work/notes"));
        assert!(listed("work/repo"));
        assert!(listed("solo"));
        // A git repo right inside a project with no git.
        assert!(listed("work/acme/site"));
        assert!(listed("solo/blog"));
        // Not the workspace, a plain subfolder, a folder two levels down, a repo inside a repo, or an unlisted folder.
        assert!(!listed("work"));
        assert!(!listed("work/notes/docs"));
        assert!(!listed("solo/drafts"));
        assert!(!listed("work/acme/site/src"));
        assert!(!listed("work/repo/inner"));
        assert!(!listed("other"));
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn keeps_a_line_that_is_no_full_path() {
        let (mut list, kept) = parse("relative/folder\n\n/work/a\n");
        assert_eq!(list, vec![PathBuf::from("/work/a")]);
        assert_eq!(kept, vec!["relative/folder".to_string()]);
        list.push(PathBuf::from("/work/b"));
        assert_eq!(parse(&joined(&list, &kept)), (list.clone(), kept.clone()));
        assert!(joined(&list, &kept).contains("relative/folder\n"));
    }

    #[test]
    fn removes_only_the_one_missing_folder() {
        let gone = |n: &str| {
            std::env::temp_dir().join(format!("whystack-gone-{}-{n}", std::process::id()))
        };
        let mut list = vec![gone("a"), gone("b")];
        drop_folder(&mut list, &gone("a"));
        assert_eq!(list, vec![gone("b")]);
    }

    #[test]
    fn does_not_read_through_a_link_out_of_the_project() {
        let base = std::env::temp_dir().join(format!("whystack-in-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let (root, out) = (base.join("repo"), base.join("out"));
        fs::create_dir_all(root.join("docs")).unwrap();
        fs::create_dir_all(&out).unwrap();
        std::os::unix::fs::symlink(&out, root.join(".claude")).unwrap();
        std::os::unix::fs::symlink(root.join("docs"), root.join(".codex")).unwrap();
        assert!(inside(&root, &root.join(".claude/settings.json")).is_err());
        assert!(inside(&root, &root.join(".codex/config.toml")).is_ok());
        assert!(inside(&root, &root.join("CLAUDE.md")).is_ok());
        for name in ["auth.json", ".env", ".env.local", "my-credentials.json"] {
            assert!(looks_secret(name), "{name}");
        }
        assert!(!looks_secret("config.toml"));
        std::os::unix::fs::symlink(&out, root.join(".github")).unwrap();
        fs::create_dir_all(out.join("prompts")).unwrap();
        fs::write(out.join("prompts/a.md"), "x").unwrap();
        fs::write(out.join("copilot-instructions.md"), "x").unwrap();
        fs::write(out.join("settings.json"), "{}").unwrap();
        let listed = setup_files(&root);
        assert!(
            listed
                .iter()
                .all(|p| !p.starts_with(".github") && !p.starts_with(".claude")),
            "{listed:?}"
        );
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn ignored_nested_file_is_found() {
        let root = std::env::temp_dir().join(format!("whystack-ign-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let init = std::process::Command::new("git")
            .arg("-C")
            .arg(&root)
            .args(["init", "-q"])
            .status();
        if !init.is_ok_and(|s| s.success()) {
            return;
        }
        fs::write(root.join(".gitignore"), "docs/\n").unwrap();
        assert!(git_ignored(&root, "docs/CLAUDE.md"));
        assert!(!git_ignored(&root, "src/CLAUDE.md"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn lists_only_setup_files() {
        let root = std::env::temp_dir().join(format!("whystack-ws-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for dir in [".claude/skills/x", "src", ".codex", ".claude/projects"] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        for file in [
            "AGENTS.md",
            "src/main.rs",
            ".claude/settings.json",
            ".claude/skills/x/SKILL.md",
            ".codex/config.toml",
            ".claude/projects/log.jsonl",
        ] {
            fs::write(root.join(file), "x").unwrap();
        }
        let files = setup_files(&root);
        assert_eq!(
            files,
            [
                ".claude/settings.json",
                ".claude/skills/x/SKILL.md",
                ".codex/config.toml",
                "AGENTS.md"
            ]
        );
        assert_eq!(markers(&root), ["AGENTS.md", ".claude", ".codex"]);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn writes_only_setup_files() {
        for ok in [
            "AGENTS.md",
            ".mcp.json",
            ".claude/settings.json",
            ".claude/skills/x/SKILL.md",
            "docs/AGENTS.md",
            ".cursorrules",
        ] {
            assert!(writable(ok).is_ok(), "{ok}");
        }
        for bad in [
            "src/main.rs",
            "../AGENTS.md",
            ".claude/../x.md",
            ".claude/.env",
            ".claude/token.json",
            ".claude/a.bin",
            ".claude/projects/x.md",
            "/AGENTS.md",
            ".claude//x.md",
        ] {
            assert!(writable(bad).is_err(), "{bad}");
        }
    }
}
