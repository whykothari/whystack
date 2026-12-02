use crate::mac::project_dir;
use crate::setup::{home, short};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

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

const SETUP_DIRS: [&str; 10] = [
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

const SKIP: [&str; 6] = [
    "node_modules",
    ".git",
    "sessions",
    "projects",
    "cache",
    "worktrees",
];

const NESTED: [&str; 3] = ["AGENTS.md", "CLAUDE.md", "GEMINI.md"];

const MAX_FILES: usize = 400;
const MAX_DEPTH: usize = 5;
const MAX_PARTS: usize = MAX_DEPTH + 1;
const MAX_TEXT: u64 = 256 * 1024;

const WORKSPACES: &str = "workspaces";
const ADDED: &str = "projects";

fn list_file(name: &str) -> Result<PathBuf, String> {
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

fn list_text(name: &str) -> Result<String, String> {
    match fs::read_to_string(list_file(name)?) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(format!("cannot read the list of {name}: {e}")),
    }
}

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

fn saved() -> Result<Vec<PathBuf>, String> {
    Ok(parse(&list_text(WORKSPACES)?).0)
}

fn added() -> Result<Vec<PathBuf>, String> {
    Ok(parse(&list_text(ADDED)?).0)
}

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

fn markers(dir: &Path) -> Vec<&'static str> {
    TOP_FILES
        .iter()
        .filter(|f| dir.join(f).is_file())
        .chain(SETUP_DIRS.iter().filter(|d| is_dir_not_link(&dir.join(d))))
        .copied()
        .collect()
}

fn subdirs(dir: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| is_dir_not_link(p))
        .filter(|p| crate::repo::main_clone(p).is_none())
        .filter(|p| {
            !p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with('.'))
        })
        .collect();
    dirs.sort();
    dirs
}

fn is_sub_project(project: &Path, dir: &Path) -> bool {
    !project.join(".git").exists() && dir.join(".git").exists()
}

fn project_row(dir: &Path, name: String) -> Value {
    json!({
        "name": name,
        "dir": short(dir),
        "git": dir.join(".git").exists(),
        "setup": markers(dir),
        "worktrees": worktrees_of(dir),
    })
}

fn common_dir(dir: &Path) -> Option<PathBuf> {
    let dot = dir.join(".git");
    if is_dir_not_link(&dot) {
        return Some(dot);
    }
    if !dot.is_file() {
        return None;
    }
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["rev-parse", "--git-common-dir"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    out.status.success().then_some(())?;
    Some(dir.join(String::from_utf8_lossy(&out.stdout).trim()))
}

fn worktree_paths(dir: &Path) -> Vec<PathBuf> {
    let Some(trees) = common_dir(dir).map(|c| c.join("worktrees")) else {
        return Vec::new();
    };
    if !trees.is_dir() || is_empty_dir(&trees) {
        return Vec::new();
    }
    let Ok(out) = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["worktree", "list", "--porcelain"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let main = fs::canonicalize(dir).ok();
    let mut paths: Vec<PathBuf> = String::from_utf8_lossy(&out.stdout)
        .split("\n\n")
        .filter(|block| {
            !block
                .lines()
                .any(|l| l == "bare" || l.starts_with("prunable"))
        })
        .filter_map(|block| block.lines().find_map(|l| l.strip_prefix("worktree ")))
        .filter_map(|path| fs::canonicalize(path).ok())
        .filter(|path| Some(path) != main.as_ref() && path.is_dir())
        .filter(|path| crate::repo::main_clone(path).is_some())
        .collect();
    paths.sort();
    paths
}

fn worktrees_of(dir: &Path) -> Vec<Value> {
    worktree_paths(dir)
        .iter()
        .map(|path| {
            json!({
                "name": file_name(path),
                "dir": short(path),
                "git": true,
                "setup": markers(path),
                "worktree": true,
                "main": short(dir),
                "mode": crate::mac::mode_of(path),
                "picked": crate::mac::picked_mode(path),
            })
        })
        .collect()
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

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

fn project_node(dir: &Path) -> Value {
    let subs: Vec<Value> = subdirs(dir)
        .into_iter()
        .filter(|d| is_sub_project(dir, d))
        .map(|inner| {
            json!({
                "name": file_name(&inner),
                "dir": short(&inner),
                "worktrees": worktrees_of(&inner),
            })
        })
        .collect();
    json!({
        "name": file_name(dir),
        "dir": short(dir),
        "git": dir.join(".git").exists(),
        "subs": subs,
        "worktrees": worktrees_of(dir),
    })
}

fn folder_tree(folder: &Path) -> Value {
    json!({
        "path": short(folder),
        "projects": subdirs(folder).iter().map(|d| project_node(d)).collect::<Vec<Value>>(),
    })
}

pub fn preview_json(body: &str) -> Result<String, String> {
    let path = path_of(body)?;
    let shown = short(&path);
    let folder = fs::canonicalize(&path)
        .ok()
        .filter(|p| p.is_dir())
        .ok_or_else(|| format!("{shown} is not a folder on this computer"))?;
    Ok(folder_tree(&folder).to_string())
}

pub fn pick_json() -> Result<String, String> {
    match pick_folder()? {
        Some(path) => preview_json(&json!({ "path": path }).to_string()),
        None => Ok(json!({ "cancelled": true }).to_string()),
    }
}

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
    Ok(
        json!({ "workspaces": list, "added": projects, "picker": cfg!(target_os = "macos") })
            .to_string(),
    )
}

fn path_of(body: &str) -> Result<PathBuf, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    expand(value["path"].as_str().ok_or("path is missing")?)
}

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
    if name == ADDED {
        if let Some(refusal) = worktree_refusal(&path) {
            return Err(refusal);
        }
    }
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

fn worktree_refusal(path: &Path) -> Option<String> {
    let main = crate::repo::main_clone(path)?;
    Some(format!(
        "{} is a worktree. Add its project {} instead.",
        file_name(path),
        short(&main)
    ))
}

const CHOOSE_SECONDS: u64 = 600;
const READY_SECONDS: u64 = 300;
static CHOOSING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static READY: std::sync::Mutex<Option<std::process::Child>> = std::sync::Mutex::new(None);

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

pub fn choose_json() -> Result<String, String> {
    match pick_folder()? {
        Some(path) => add_json(&json!({ "path": path }).to_string()),
        None => Ok(json!({ "cancelled": true }).to_string()),
    }
}

fn pick_folder() -> Result<Option<String>, String> {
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
    Ok((!path.is_empty()).then_some(path))
}

fn folder_dialog() -> Result<String, String> {
    use std::io::{Read, Write};
    use std::time::{Duration, Instant};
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

fn drop_folder(list: &mut Vec<PathBuf>, path: &Path) {
    let real = fs::canonicalize(path).ok();
    list.retain(|p| p != path && (real.is_none() || fs::canonicalize(p).ok() != real));
}

pub(crate) fn allowed(dir: &str) -> Result<PathBuf, String> {
    project_dir(dir).or_else(|_| workspace_project(dir))
}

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

fn is_listed(dir: &Path, workspaces: &[PathBuf], projects: &[PathBuf]) -> bool {
    let is_project = |d: &Path| {
        workspaces.iter().any(|w| d.parent() == Some(w.as_path()))
            || projects.iter().any(|p| p == d)
    };
    let listed = |d: &Path| {
        is_project(d)
            || d.parent()
                .is_some_and(|p| is_project(p) && is_sub_project(p, d))
    };
    match crate::repo::main_clone(dir) {
        Some(main) => listed(&main) && worktree_paths(&main).iter().any(|w| w == dir),
        None => listed(dir),
    }
}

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

fn setup_files(root: &Path) -> Vec<String> {
    let mut out: Vec<String> = TOP_FILES
        .iter()
        .filter(|f| root.join(f).is_file() && inside(root, &root.join(f)).is_ok())
        .map(|f| f.to_string())
        .collect();
    for dir in SETUP_DIRS {
        let full = root.join(dir);
        if is_dir_not_link(&full) && inside(root, &full.join("x")).is_ok() {
            walk(root, &full, dir.split('/').count(), &mut out);
        }
    }
    let ls_files = |kind: &[&str]| {
        std::process::Command::new("git")
            .arg("-C")
            .arg(root)
            .arg("ls-files")
            .args(kind)
            .args(["-z", "--"])
            .args(NESTED.iter().map(|n| format!(":(glob)**/{n}")))
            .output()
            .ok()
            .filter(|found| found.status.success())
            .map(|found| String::from_utf8_lossy(&found.stdout).into_owned())
    };
    match ls_files(&["--cached", "--others", "--exclude-standard"]) {
        Some(found) => {
            let deleted = ls_files(&["--deleted"]).unwrap_or_default();
            let deleted: std::collections::HashSet<&str> = deleted.split('\0').collect();
            for path in found.split('\0') {
                let skipped = path.split('/').any(|part| SKIP.contains(&part));
                let deep = path.split('/').count() > MAX_PARTS;
                let gone = deleted.contains(path);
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
        None => nested_walk(root, root, 0, &mut out),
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

fn hidden_nested(path: &str) -> bool {
    let mut folders = path.split('/').rev().skip(1);
    folders.any(|part| part.starts_with('.'))
        && !SETUP_DIRS
            .iter()
            .any(|d| path.starts_with(&format!("{d}/")))
}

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

fn git_ignored(root: &Path, path: &str) -> bool {
    std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["check-ignore", "-q", "--", path])
        .status()
        .is_ok_and(|s| s.success())
}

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
    let mut dir = full.parent();
    while let Some(folder) = dir.filter(|d| *d != root && is_empty_dir(d)) {
        if fs::remove_dir(folder).is_err() {
            break;
        }
        dir = folder.parent();
    }
    Ok(json!({ "ok": true }).to_string())
}

fn tracked(root: &Path, path: &str) -> bool {
    std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["ls-files", "--error-unmatch", "--", path])
        .output()
        .is_ok_and(|out| out.status.success())
}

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
        let space = worktree_space("space");
        let names: Vec<Value> = projects_in(&space)
            .iter()
            .map(|p| p["name"].clone())
            .collect();
        assert_eq!(names, vec![json!("main")]);
        fs::remove_dir_all(&space).unwrap();
    }

    fn git(dir: &Path, args: &[&str]) {
        let ok = std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(args)
            .output()
            .unwrap()
            .status
            .success();
        assert!(ok, "git {args:?}");
    }

    fn worktree_space(name: &str) -> PathBuf {
        let space = std::env::temp_dir().join(format!("whystack-{name}-{}", std::process::id()));
        fs::create_dir_all(space.join("main")).unwrap();
        let space = fs::canonicalize(&space).unwrap();
        let main = space.join("main");
        git(&main, &["init", "-q"]);
        git(&main, &["commit", "-q", "--allow-empty", "-m", "first"]);
        git(&main, &["worktree", "add", "-q", ".claude/worktrees/deep"]);
        git(&main, &["worktree", "add", "-q", "../side"]);
        space
    }

    #[test]
    fn a_worktree_cannot_be_added_as_a_project() {
        let space = worktree_space("tree-add");
        let main = space.join("main");
        let refusal = worktree_refusal(&space.join("side")).unwrap();
        assert_eq!(
            refusal,
            format!(
                "side is a worktree. Add its project {} instead.",
                short(&main)
            )
        );
        assert!(worktree_refusal(&main.join(".claude/worktrees/deep")).is_some());
        assert_eq!(worktree_refusal(&main), None);
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn a_submodule_lists_its_worktrees() {
        let space = std::env::temp_dir().join(format!("whystack-subtree-{}", std::process::id()));
        fs::create_dir_all(space.join("lib")).unwrap();
        fs::create_dir_all(space.join("top")).unwrap();
        let space = fs::canonicalize(&space).unwrap();
        git(&space.join("lib"), &["init", "-q"]);
        git(
            &space.join("lib"),
            &["commit", "-q", "--allow-empty", "-m", "first"],
        );
        let top = space.join("top");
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
        assert_eq!(worktree_paths(&top.join("lib")), vec![space.join("tree")]);
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn a_project_lists_its_worktrees_as_children() {
        let space = worktree_space("trees");
        let rows = projects_in(&space);
        let names: Vec<Value> = rows.iter().map(|p| p["name"].clone()).collect();
        assert_eq!(names, vec![json!("main")]);
        let trees = rows[0]["worktrees"].as_array().unwrap();
        let names: Vec<Value> = trees.iter().map(|t| t["name"].clone()).collect();
        assert_eq!(names, vec![json!("deep"), json!("side")]);
        for tree in trees {
            assert_eq!(tree["worktree"], json!(true));
            assert_eq!(tree["main"], json!(short(&space.join("main"))));
            assert!(tree["worktrees"].is_null());
        }
        assert_eq!(
            trees[0]["dir"],
            json!(short(&space.join("main/.claude/worktrees/deep")))
        );
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn a_gone_worktree_is_not_listed() {
        let space = worktree_space("gone");
        fs::remove_dir_all(space.join("side")).unwrap();
        let rows = projects_in(&space);
        let names: Vec<Value> = rows[0]["worktrees"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].clone())
            .collect();
        assert_eq!(names, vec![json!("deep")]);
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn a_worktree_of_a_listed_project_can_get_a_mode() {
        let space = worktree_space("tree-listed");
        let workspaces = [space.clone()];
        assert!(is_listed(
            &space.join("main/.claude/worktrees/deep"),
            &workspaces,
            &[]
        ));
        assert!(is_listed(&space.join("side"), &workspaces, &[]));
        assert!(!is_listed(&space.join("side"), &[], &[]));
        let other = space.join("main/.claude/worktrees/fake");
        fs::create_dir_all(&other).unwrap();
        fs::write(
            other.join(".git"),
            format!(
                "gitdir: {}\n",
                space.join("main/.git/worktrees/deep").display()
            ),
        )
        .unwrap();
        assert!(!is_listed(&other, &workspaces, &[]));
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn a_picked_folder_shows_sub_projects_and_worktrees_under_their_project() {
        let space = std::env::temp_dir().join(format!("whystack-pick-{}", std::process::id()));
        fs::create_dir_all(space.join("app")).unwrap();
        let space = fs::canonicalize(&space).unwrap();
        git(&space.join("app"), &["init", "-q"]);
        git(
            &space.join("app"),
            &["commit", "-q", "--allow-empty", "-m", "first"],
        );
        git(
            &space.join("app"),
            &["worktree", "add", "-q", ".claude/worktrees/feature"],
        );
        fs::create_dir_all(space.join("acme/site/.git")).unwrap();

        let tree = folder_tree(&space);
        let projects = tree["projects"].as_array().unwrap();
        let names: Vec<&str> = projects
            .iter()
            .map(|p| p["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, vec!["acme", "app"]);
        assert_eq!(projects[0]["subs"][0]["name"], "site");
        assert_eq!(projects[1]["worktrees"][0]["name"], "feature");
        assert!(projects[1]["subs"].as_array().unwrap().is_empty());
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

        assert!(listed("work/notes"));
        assert!(listed("work/repo"));
        assert!(listed("solo"));
        assert!(listed("work/acme/site"));
        assert!(listed("solo/blog"));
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
    fn leaves_out_a_deleted_tracked_file() {
        let root = std::env::temp_dir().join(format!("whystack-del-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for dir in ["a", "b"] {
            fs::create_dir_all(root.join(dir)).unwrap();
            fs::write(root.join(dir).join("CLAUDE.md"), "x").unwrap();
        }
        let git = |args: &[&str]| {
            std::process::Command::new("git")
                .arg("-C")
                .arg(&root)
                .args(args)
                .status()
                .is_ok_and(|s| s.success())
        };
        if !git(&["init", "-q"]) || !git(&["add", "."]) {
            let _ = fs::remove_dir_all(&root);
            return;
        }
        fs::remove_file(root.join("a/CLAUDE.md")).unwrap();
        assert_eq!(setup_files(&root), ["b/CLAUDE.md"]);
        fs::remove_dir_all(&root).unwrap();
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
