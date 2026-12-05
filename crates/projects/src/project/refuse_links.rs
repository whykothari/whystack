use super::is_git;
use whystack_base::run_program::{self, Spec};
use whystack_stack::find_stack::short;
use std::fs;
use std::path::Path;

pub const LINK_CHECKS: [&str; 14] = [
    ".whystack",
    ".whystack/config.toml",
    ".whystack/config.toml.new",
    ".claude",
    ".claude/settings.local.json",
    ".claude/settings.local.json.new",
    ".codex",
    ".codex/config.toml",
    ".codex/config.toml.new",
    ".git/info/exclude",
    ".github",
    ".github/copilot",
    ".github/copilot/settings.local.json",
    ".github/copilot/settings.local.json.new",
];

pub fn no_links(dir: &Path) -> Result<(), String> {
    for rel in LINK_CHECKS {
        if fs::symlink_metadata(dir.join(rel)).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err(format!(
                "{}/{rel} is a symbolic link, so whystack writes nothing there. Nothing changed",
                short(dir)
            ));
        }
    }
    Ok(())
}

pub fn codex_files(dir: &Path) -> Vec<String> {
    if is_git(dir) {
        return run_program::run_ok(Spec::new("git").arg("-C").arg(dir).args([
            "ls-files",
            "-co",
            "--",
            ":(glob)**/.codex/**",
        ]))
        .map(|out| out.lines().map(str::to_string).collect())
        .unwrap_or_default();
    }
    let mut found = Vec::new();
    walk_codex(dir, dir, &mut found);
    found.retain(|f| {
        let parts: Vec<&str> = f.split('/').collect();
        parts.len() < 3 || !dir.join(parts[0]).join(".git").exists()
    });
    found.sort();
    found
}

fn walk_codex(root: &Path, at: &Path, found: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(at) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            walk_codex(root, &path, found);
            continue;
        }
        let Ok(rel) = path.strip_prefix(root) else {
            continue;
        };
        let rel = rel.display().to_string();
        let parts: Vec<&str> = rel.split('/').collect();
        if parts[..parts.len() - 1].contains(&".codex") {
            found.push(rel);
        }
    }
}
