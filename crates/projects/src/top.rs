use whystack_base::run_program::{self, Spec};
use whystack_stack::find_stack::{home, short};
use std::fs;
use std::path::{Path, PathBuf};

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

pub fn canon(path: &Path) -> Option<PathBuf> {
    fs::canonicalize(path).ok()
}

pub fn list_paths(file: &Path) -> Vec<PathBuf> {
    let Ok(text) = fs::read_to_string(file) else {
        return Vec::new();
    };
    let home = home().unwrap_or_default();
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            let path = if line == "~" {
                home.clone()
            } else if let Some(rest) = line.strip_prefix("~/") {
                home.join(rest)
            } else if line.starts_with('/') {
                PathBuf::from(line)
            } else {
                return None;
            };
            canon(&path)
        })
        .collect()
}

fn text(path: &Path) -> String {
    path.display().to_string()
}

fn first_part(rest: &str) -> &str {
    rest.split('/').next().unwrap_or(rest)
}

pub fn workspace_top(dir: &Path, workspaces: &[PathBuf], added: &[PathBuf]) -> Option<PathBuf> {
    let dir_text = text(dir);
    let mut top = String::new();
    for w in workspaces {
        let w = text(w).trim_end_matches('/').to_string();
        let Some(rest) = dir_text.strip_prefix(&format!("{w}/")) else {
            continue;
        };
        if rest.is_empty() || rest.starts_with('.') {
            continue;
        }
        let sub = format!("{w}/{}", first_part(rest));
        if sub.len() > top.len() {
            top = sub;
        }
    }
    for w in added {
        let w = text(w).trim_end_matches('/').to_string();
        if format!("{dir_text}/").starts_with(&format!("{w}/")) && w.len() > top.len() {
            top = w;
        }
    }
    if top.is_empty() {
        return None;
    }
    let top_path = PathBuf::from(&top);
    if dir_text != top && !top_path.join(".git").exists() {
        let rest = dir_text.strip_prefix(&format!("{top}/")).unwrap_or("");
        let part = first_part(rest);
        let sub = top_path.join(part);
        if !part.starts_with('.') && sub.join(".git").exists() {
            return Some(sub);
        }
    }
    Some(top_path)
}

pub fn git_top(dir: &Path) -> Option<PathBuf> {
    let out = run_program::run_ok(
        Spec::new("git")
            .arg("-C")
            .arg(dir)
            .args(["rev-parse", "--show-toplevel"]),
    )?;
    canon(Path::new(out.trim()))
}

pub fn project_top(
    dir: &Path,
    workspaces: &[PathBuf],
    added: &[PathBuf],
    say: &mut Vec<String>,
) -> Result<PathBuf, String> {
    let dir = canon(dir).ok_or_else(|| format!("{} is no folder", dir.display()))?;
    let home_dir = home().and_then(|h| canon(&h)).unwrap_or_default();
    let found_git = git_top(&dir);
    let top = if let Some(main) = found_git.as_deref().and_then(whystack_stack::repo::main_clone) {
        let top = found_git.clone().unwrap_or_default();
        say.push(format!(
            "{} is a worktree of {}, so the mode goes only to this worktree of {}",
            short(&top),
            short(&main),
            short(&main)
        ));
        top
    } else if let Some(top) = workspace_top(&dir, workspaces, added) {
        top
    } else if let Some(top) = found_git {
        top
    } else {
        let mut at = dir.clone();
        let mut top = dir.clone();
        while at != Path::new("/") && at != home_dir {
            if at.join(".whystack/config.toml").is_file() {
                top = at.clone();
                break;
            }
            match at.parent() {
                Some(up) => at = up.to_path_buf(),
                None => break,
            }
        }
        top
    };
    if format!("{}/", home_dir.display()).starts_with(&format!(
        "{}/",
        top.display().to_string().trim_end_matches('/')
    )) {
        let shown = if top == home_dir {
            "~".to_string()
        } else {
            top.display().to_string()
        };
        return Err(format!(
            "{shown} holds the home folder, so it gets no mode. Pick a project folder"
        ));
    }
    Ok(top)
}

pub fn is_git(dir: &Path) -> bool {
    run_program::run_ok(
        Spec::new("git")
            .arg("-C")
            .arg(dir)
            .args(["rev-parse", "--git-dir"]),
    )
    .is_some()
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

pub fn worktree_id(dir: &Path) -> Option<String> {
    use std::os::unix::fs::MetadataExt;
    let git_dir = run_program::run_ok(
        Spec::new("git")
            .arg("-C")
            .arg(dir)
            .args(["rev-parse", "--absolute-git-dir"]),
    )?;
    fs::metadata(git_dir.trim())
        .ok()
        .map(|m| m.ino().to_string())
}

pub fn worktree_gone(dir: &Path, main: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    if !main.is_absolute() || !main.is_dir() {
        return false;
    }
    let mut up = dir.parent().map(Path::to_path_buf).unwrap_or_default();
    while !up.exists() {
        match up.parent() {
            Some(p) => up = p.to_path_buf(),
            None => return false,
        }
    }
    if fs::metadata(&up).map_or(true, |m| m.permissions().mode() & 0o111 == 0) {
        return false;
    }
    let Some(list) = run_program::run_ok(
        Spec::new("git")
            .arg("-C")
            .arg(main)
            .args(["worktree", "list", "--porcelain"]),
    ) else {
        return false;
    };
    let want = format!("worktree {}", dir.display());
    let (mut found, mut here, mut prunable) = (false, false, false);
    for line in list.lines() {
        if line == want {
            found = true;
            here = true;
        } else if line.starts_with("worktree ") {
            here = false;
        } else if here && line.starts_with("prunable") {
            prunable = true;
        }
    }
    !found || prunable
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_top_in_a_workspace() {
        let root = std::env::temp_dir().join(format!("whystack-top-{}", std::process::id()));
        let ws = root.join("ws");
        fs::create_dir_all(ws.join("notes/deep")).unwrap();
        fs::create_dir_all(ws.join("acme/site/.git")).unwrap();
        fs::create_dir_all(ws.join("acme/site/src")).unwrap();
        let ws = canon(&ws).unwrap();
        assert_eq!(
            workspace_top(&ws.join("notes/deep"), std::slice::from_ref(&ws), &[]),
            Some(ws.join("notes"))
        );
        assert_eq!(
            workspace_top(&ws.join("acme/site/src"), std::slice::from_ref(&ws), &[]),
            Some(ws.join("acme/site"))
        );
        assert_eq!(workspace_top(&ws, std::slice::from_ref(&ws), &[]), None);
        fs::remove_dir_all(root).unwrap();
    }
}
