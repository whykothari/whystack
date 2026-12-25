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

pub const SKIP: [&str; 8] =
    ["node_modules", ".git", "sessions", "projects", "cache", "worktrees", "secrets", "credentials"];

pub const NESTED: [&str; 3] = ["AGENTS.md", "CLAUDE.md", "GEMINI.md"];

pub const MAX_FILES: usize = 2000;

pub const MAX_DEPTH: usize = 5;

pub const SHOWN_DEPTH: usize = 10;

pub const MAX_PARTS: usize = MAX_DEPTH + 1;

pub const MAX_TEXT: u64 = 256 * 1024;

pub fn looks_secret(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    ["credential", "token", "secret", "password", ".env"].iter().any(|word| name.contains(word))
        || name == "auth.json"
        || [".key", ".pem", ".p12"].iter().any(|end| name.ends_with(end))
}

pub fn walk(root: &Path, dir: &Path, depth: usize, deepest: usize, out: &mut Vec<String>) {
    if depth > deepest || out.len() >= MAX_FILES {
        return;
    }
    let mut entries: Vec<PathBuf> = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
    entries.sort();
    for path in entries {
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if meta.is_dir() {
            if !SKIP.contains(&name.as_ref()) {
                walk(root, &path, depth + 1, deepest, out);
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
    let mut entries: Vec<PathBuf> = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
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
    files_down_to(root, MAX_DEPTH)
}

pub fn shown_files(root: &Path) -> Vec<String> {
    files_down_to(root, SHOWN_DEPTH)
}

fn files_down_to(root: &Path, deepest: usize) -> Vec<String> {
    let mut out: Vec<String> = TOP_FILES
        .iter()
        .filter(|f| root.join(f).is_file() && inside(root, &root.join(f)).is_ok())
        .map(|f| f.to_string())
        .collect();
    for dir in SETUP_DIRS {
        let full = root.join(dir);
        if inside(root, &full.join("x")).is_err() {
            continue;
        }
        if full.is_symlink() {
            out.push(dir.to_string());
        } else if full.is_dir() {
            walk(root, &full, dir.split('/').count(), deepest, &mut out);
        }
    }
    let ls_files = |kind: &[&str]| {
        run_program::run_ok(
            Spec::new("git")
                .arg("-C")
                .arg(root)
                .arg("ls-files")
                .args(kind)
                .args(["-z", "--"])
                .args(NESTED.iter().map(|n| format!(":(glob)**/{n}"))),
        )
    };
    match ls_files(&["--cached", "--others", "--exclude-standard"]) {
        Some(found) => {
            let deleted = ls_files(&["--deleted"]).unwrap_or_default();
            let deleted: std::collections::HashSet<&str> = deleted.split('\0').collect();
            for path in found.split('\0') {
                let skipped = path.split('/').any(|part| SKIP.contains(&part));
                let deep = path.split('/').count() > MAX_PARTS;
                let gone = deleted.contains(path);
                if path.contains('/') && !skipped && !deep && !gone && !hidden_nested(path) && out.len() < MAX_FILES {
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
    let files = shown_files(&root);
    Ok(json!({
        "dir": short(&root),
        "files": files,
        "full": files.len() >= MAX_FILES,
    })
    .to_string())
}

pub fn hidden_nested(path: &str) -> bool {
    let mut folders = path.split('/').rev().skip(1);
    folders.any(|part| part.starts_with('.')) && !SETUP_DIRS.iter().any(|d| path.starts_with(&format!("{d}/")))
}
