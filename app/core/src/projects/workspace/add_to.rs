use super::*;

pub fn add_to(name: &str, body: &str) -> Result<String, String> {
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

pub fn worktree_refusal(path: &Path) -> Option<String> {
    let main = crate::repo::main_clone(path)?;
    Some(format!(
        "{} is a worktree. Add its project {} instead.",
        file_name(path),
        short(&main)
    ))
}

pub const CHOOSE_SECONDS: u64 = 600;
pub const READY_SECONDS: u64 = 300;
pub static CHOOSING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub static READY: std::sync::Mutex<Option<std::process::Child>> = std::sync::Mutex::new(None);

pub const FOLDER_DIALOG: &str = r#"ObjC.import("Cocoa");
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

pub fn ready_lock() -> std::sync::MutexGuard<'static, Option<std::process::Child>> {
    READY.lock().unwrap_or_else(|p| p.into_inner())
}

pub fn spawn_helper() -> Result<std::process::Child, String> {
    use std::process::{Command, Stdio};
    Command::new(crate::mac::OSASCRIPT)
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

pub fn pick_folder() -> Result<Option<String>, String> {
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

pub fn folder_dialog() -> Result<String, String> {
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

pub fn remove_from(name: &str, body: &str) -> Result<String, String> {
    let path = path_of(body)?;
    let _lock = list_lock();
    let (mut list, kept) = parse(&list_text(name)?);
    drop_folder(&mut list, &path);
    store(name, &list, &kept)?;
    workspaces_json()
}

pub fn drop_folder(list: &mut Vec<PathBuf>, path: &Path) {
    let real = fs::canonicalize(path).ok();
    list.retain(|p| p != path && (real.is_none() || fs::canonicalize(p).ok() != real));
}

pub fn allowed(dir: &str) -> Result<PathBuf, String> {
    project_dir(dir).or_else(|_| workspace_project(dir))
}

pub fn workspace_project(dir: &str) -> Result<PathBuf, String> {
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

pub fn is_listed(dir: &Path, workspaces: &[PathBuf], projects: &[PathBuf]) -> bool {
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

pub fn looks_secret(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    ["credential", "token", "secret", "password", ".env"]
        .iter()
        .any(|word| name.contains(word))
        || name == "auth.json"
        || [".key", ".pem", ".p12"]
            .iter()
            .any(|end| name.ends_with(end))
}

pub fn walk(root: &Path, dir: &Path, depth: usize, out: &mut Vec<String>) {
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

pub fn nested_walk(root: &Path, dir: &Path, depth: usize, out: &mut Vec<String>) {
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

pub fn setup_files(root: &Path) -> Vec<String> {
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

pub fn hidden_nested(path: &str) -> bool {
    let mut folders = path.split('/').rev().skip(1);
    folders.any(|part| part.starts_with('.'))
        && !SETUP_DIRS
            .iter()
            .any(|d| path.starts_with(&format!("{d}/")))
}
