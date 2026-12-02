use super::*;

pub const TOP_FILES: [&str; 10] = [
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

pub const SETUP_DIRS: [&str; 10] = [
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

pub const SKIP: [&str; 6] = [
    "node_modules",
    ".git",
    "sessions",
    "projects",
    "cache",
    "worktrees",
];

pub const NESTED: [&str; 3] = ["AGENTS.md", "CLAUDE.md", "GEMINI.md"];

pub const MAX_FILES: usize = 400;
pub const MAX_DEPTH: usize = 5;
pub const MAX_PARTS: usize = MAX_DEPTH + 1;
pub const MAX_TEXT: u64 = 256 * 1024;

pub const WORKSPACES: &str = "workspaces";
pub const ADDED: &str = "projects";

pub fn list_file(name: &str) -> Result<PathBuf, String> {
    if crate::setup::in_home() {
        return Ok(crate::mac::state_dir()?.join(name));
    }
    Ok(home()
        .ok_or("cannot find your home folder")?
        .join(".config/whystack")
        .join(name))
}

pub fn expand(path: &str) -> Result<PathBuf, String> {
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

pub fn list_text(name: &str) -> Result<String, String> {
    match fs::read_to_string(list_file(name)?) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(format!("cannot read the list of {name}: {e}")),
    }
}

pub fn parse(text: &str) -> (Vec<PathBuf>, Vec<String>) {
    let (mut list, mut kept) = (Vec::new(), Vec::new());
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        match expand(line) {
            Ok(path) => list.push(path),
            Err(_) => kept.push(line.to_string()),
        }
    }
    (list, kept)
}

pub fn saved() -> Result<Vec<PathBuf>, String> {
    Ok(parse(&list_text(WORKSPACES)?).0)
}

pub fn added() -> Result<Vec<PathBuf>, String> {
    Ok(parse(&list_text(ADDED)?).0)
}

pub fn joined(list: &[PathBuf], kept: &[String]) -> String {
    list.iter()
        .map(|p| short(p))
        .chain(kept.iter().cloned())
        .map(|l| format!("{l}\n"))
        .collect()
}

pub fn store(name: &str, list: &[PathBuf], kept: &[String]) -> Result<(), String> {
    let file = list_file(name)?;
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("cannot make {}: {e}", dir.display()))?;
    }
    crate::atomic::write(&file, joined(list, kept), None)
        .map_err(|e| format!("cannot write {}: {e}", file.display()))
}

pub fn is_empty_dir(dir: &Path) -> bool {
    fs::read_dir(dir).is_ok_and(|mut entries| entries.next().is_none())
}

pub fn is_dir_not_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
}

pub fn markers(dir: &Path) -> Vec<&'static str> {
    TOP_FILES
        .iter()
        .filter(|f| dir.join(f).is_file())
        .chain(SETUP_DIRS.iter().filter(|d| is_dir_not_link(&dir.join(d))))
        .copied()
        .collect()
}

pub fn subdirs(dir: &Path) -> Vec<PathBuf> {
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

pub fn is_sub_project(project: &Path, dir: &Path) -> bool {
    !project.join(".git").exists() && dir.join(".git").exists()
}

pub fn project_row(dir: &Path, name: String) -> Value {
    json!({
        "name": name,
        "dir": short(dir),
        "git": dir.join(".git").exists(),
        "setup": markers(dir),
        "worktrees": worktrees_of(dir),
    })
}

pub fn common_dir(dir: &Path) -> Option<PathBuf> {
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

pub fn worktree_paths(dir: &Path) -> Vec<PathBuf> {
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

pub fn worktrees_of(dir: &Path) -> Vec<Value> {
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

pub fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

pub fn with_sub_projects(dir: &Path) -> Vec<Value> {
    let mut rows = vec![project_row(dir, file_name(dir))];
    for inner in subdirs(dir).into_iter().filter(|d| is_sub_project(dir, d)) {
        rows.push(project_row(
            &inner,
            format!("{}/{}", file_name(dir), file_name(&inner)),
        ));
    }
    rows
}

pub fn project_node(dir: &Path) -> Value {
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

pub fn folder_tree(folder: &Path) -> Value {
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

pub fn projects_in(workspace: &Path) -> Vec<Value> {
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

pub fn path_of(body: &str) -> Result<PathBuf, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    expand(value["path"].as_str().ok_or("path is missing")?)
}

pub static LIST: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub fn list_lock() -> std::sync::MutexGuard<'static, ()> {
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
