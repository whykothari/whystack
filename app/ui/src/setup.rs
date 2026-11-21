//! Where the stack is. Both whystack commands look first in the whystack home, ~/.whystack, then in ~/.config/whystack/repo.
//! The whystack repo keeps its stack in stack/, next to app/. A stack repo of its own keeps it at the top.

use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::RwLock;

const REPO_URL: &str = "https://github.com/whykothari/whystack.git";
const MAX_PATH: usize = 1024;

static ROOT: RwLock<Option<PathBuf>> = RwLock::new(None);

pub fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

fn config_file() -> Option<PathBuf> {
    home().map(|h| h.join(".config/whystack/repo"))
}

/// "stack/" for the whystack repo, or "" for a stack repo of its own.
pub fn stack_prefix(repo: &Path) -> &'static str {
    if repo.join("stack/roles").is_dir() {
        "stack/"
    } else {
        ""
    }
}

fn is_repo(dir: &Path) -> bool {
    dir.join(stack_prefix(dir)).join("roles").is_dir()
}

fn expand(text: &str) -> Option<PathBuf> {
    let text = text.trim();
    if text == "~" {
        return home();
    }
    match text.strip_prefix("~/") {
        Some(rest) => home().map(|h| h.join(rest)),
        None => Some(PathBuf::from(text)),
    }
}

/// A path inside home as ~/..., so the page shows no user name.
pub fn short(path: &Path) -> String {
    match home().and_then(|h| path.strip_prefix(h).ok().map(Path::to_path_buf)) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_string(),
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}

/// The bare stack that "Start a new stack" makes. bin/whystack init copies the same app/skeleton folder.
const SKELETON: &[(&str, &str)] = &[
    (
        ".agents/plugins/marketplace.json",
        include_str!("../../skeleton/.agents/plugins/marketplace.json"),
    ),
    (
        ".claude-plugin/marketplace.json",
        include_str!("../../skeleton/.claude-plugin/marketplace.json"),
    ),
    ("README.md", include_str!("../../skeleton/README.md")),
    (".gitignore", include_str!("../../skeleton/.gitignore")),
    (
        "agents/AGENTS.md",
        include_str!("../../skeleton/agents/AGENTS.md"),
    ),
    (
        "agents/claude/CLAUDE.md",
        include_str!("../../skeleton/agents/claude/CLAUDE.md"),
    ),
    (
        "agents/stack.toml",
        include_str!("../../skeleton/agents/stack.toml"),
    ),
    (
        "roles/core/mcp.json",
        include_str!("../../skeleton/roles/core/mcp.json"),
    ),
    (
        "roles/core/plugin.json",
        include_str!("../../skeleton/roles/core/plugin.json"),
    ),
    ("roles/core/skills/.gitkeep", ""),
    ("tools/.gitkeep", ""),
];

/// The marketplace name of a new stack: its folder name in lower case, with a dash for each other character.
fn stack_name(dir: &Path) -> String {
    let raw = dir
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let name: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let name = name.trim_matches(|c| c == '-' || c == '.');
    if name.is_empty() {
        "stack".to_string()
    } else {
        name.to_string()
    }
}

fn make_skeleton(dir: &Path) -> Result<(), String> {
    // Make the folder first, so the real paths below can be compared.
    fs::create_dir_all(dir).map_err(|e| format!("cannot make {}: {e}", short(dir)))?;
    let home = whystack_home().and_then(|h| fs::canonicalize(h).ok());
    let is_home = home.is_some() && fs::canonicalize(dir).ok() == home;
    // The name whystack is the upstream marketplace, so a home takes its own name, as in bin/whystack.
    let name = if is_home { "whystack-home".to_string() } else { stack_name(dir) };
    for (path, text) in SKELETON {
        let file = dir.join(path);
        if let Some(parent) = file.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("cannot make {}: {e}", short(parent)))?;
        }
        fs::write(&file, text.replace("__NAME__", &name))
            .map_err(|e| format!("cannot write {}: {e}", short(&file)))?;
    }
    // The home is a plain folder. A user who wants it on more computers makes it a git repo.
    if is_home {
        return Ok(());
    }
    git(&["init", "--quiet"], Some(dir))
}

fn git(args: &[&str], dir: Option<&Path>) -> Result<(), String> {
    let mut command = Command::new("git");
    if let Some(dir) = dir {
        command.arg("-C").arg(dir);
    }
    let out = command
        .args(args)
        // With no terminal, git must fail at once and not wait for a password.
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cannot run git: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!(
            "git {} failed: {}",
            args[0],
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

/// A git URL that git clone takes as a URL, never as an option or a local path.
fn git_url(text: &str) -> Result<&str, String> {
    let ok =
        (text.starts_with("https://") || text.starts_with("ssh://") || text.starts_with("git@"))
            && text.len() <= MAX_PATH
            && !text.chars().any(|c| c.is_whitespace() || c.is_control());
    if ok {
        Ok(text)
    } else {
        Err("enter a git URL that starts with https://, ssh://, or git@".to_string())
    }
}

fn is_empty_dir(dir: &Path) -> bool {
    fs::read_dir(dir)
        .map(|mut entries| entries.next().is_none())
        .unwrap_or(false)
}

/// --first-run: show the first-run page even in a build from a clone, to test it with a scratch HOME.
pub fn forget_own() {
    let from_config = config_file().is_some_and(|f| f.exists());
    if !from_config && !in_home() {
        *ROOT.write().unwrap_or_else(|p| p.into_inner()) = None;
    }
}

/// The user's whystack home: $WHYSTACK_HOME, else ~/.whystack. It can be a folder or a link to one.
/// A relative $WHYSTACK_HOME means nothing to an app with no fixed folder, so the app ignores it. bin/whystack refuses it.
pub fn whystack_home() -> Option<PathBuf> {
    match std::env::var_os("WHYSTACK_HOME") {
        Some(dir) if Path::new(&dir).is_absolute() => Some(PathBuf::from(dir)),
        _ => home().map(|h| h.join(".whystack")),
    }
}

/// True when the stack in use is the whystack home. Then machine files go in its state/ and projects/ folders.
/// An old whystack clone at ~/.whystack has stack/roles, not roles/, so it is not a home.
pub fn in_home() -> bool {
    let home = whystack_home()
        .and_then(|dir| fs::canonicalize(dir).ok())
        .filter(|dir| dir.join("roles").is_dir());
    home.is_some() && root().ok() == home
}

/// The whystack home wins, as in bin/whystack. Until a user has one, the config file comes next,
/// and a build from a clone falls back to that clone. All use the real path, as bin/whystack does with pwd -P.
pub fn load() {
    let from_home = whystack_home()
        .and_then(|dir| fs::canonicalize(dir).ok())
        .filter(|dir| dir.join("roles").is_dir());
    let from_config = config_file()
        .and_then(|file| fs::read_to_string(file).ok())
        .and_then(|text| expand(&text))
        .and_then(|dir| fs::canonicalize(dir).ok())
        .filter(|dir| is_repo(dir));
    // A build from a clone runs in app/ui, two folders down from the repo.
    let own = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .and_then(|dir| fs::canonicalize(dir).ok())
        .filter(|dir| is_repo(dir));
    *ROOT.write().unwrap_or_else(|p| p.into_inner()) = from_home.or(from_config).or(own);
}

pub fn root() -> Result<PathBuf, String> {
    ROOT.read()
        .unwrap_or_else(|p| p.into_inner())
        .clone()
        .ok_or_else(|| "no whystack repo is set up yet".to_string())
}

/// The folder with roles/, tools/, and agents/.
pub fn stack() -> Result<PathBuf, String> {
    let repo = root()?;
    Ok(match stack_prefix(&repo) {
        "" => repo,
        prefix => repo.join(prefix.trim_end_matches('/')),
    })
}

/// First run, with three kinds:
/// "whystack": use a whystack clone that is there, or clone one into a new folder.
/// "own": use a stack folder that is there, or clone a stack from a git URL into a new folder.
/// "new": make a bare stack in a new or empty folder.
pub fn setup_json(body: &str) -> Result<String, String> {
    let value: serde_json::Value =
        serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let field = |key: &str| {
        value
            .get(key)
            .and_then(|v| v.as_str())
            .map(str::trim)
            .unwrap_or("")
    };
    let text = Some(field("path"))
        .filter(|s| !s.is_empty() && s.len() <= MAX_PATH)
        .ok_or("enter a folder path")?;
    let dir = expand(text).ok_or("cannot find your home folder")?;
    if !dir.is_absolute() {
        return Err("enter a full path, such as ~/.whystack".to_string());
    }
    let fresh = !dir.exists() || is_empty_dir(&dir);
    match field("kind") {
        "" | "whystack" if !fresh => {
            if !is_repo(&dir) {
                return Err(format!(
                    "{text} has no stack in it. Enter a new folder, or a whystack clone."
                ));
            }
        }
        "" | "whystack" => clone(REPO_URL, &dir)?,
        "own" => match field("url") {
            "" if fresh => {
                return Err(format!(
                    "{text} has no stack in it. Enter the git URL of your stack, or the folder of a stack that is on this computer."
                ));
            }
            "" if !is_repo(&dir) => {
                return Err(format!("{text} has no roles/ or stack/roles/ folder."));
            }
            "" => {}
            _ if !fresh => {
                return Err(format!(
                    "{text} is not empty. Enter a new folder for the clone."
                ));
            }
            url => {
                clone(git_url(url)?, &dir)?;
                if !is_repo(&dir) {
                    return Err(format!(
                        "the clone in {text} has no roles/ or stack/roles/ folder, so it is not a stack. Delete the folder, or add roles/ to it."
                    ));
                }
            }
        },
        "new" if !fresh => {
            return Err(format!(
                "{text} is not empty. Enter a new folder for the new stack."
            ));
        }
        "new" => make_skeleton(&dir)?,
        other => return Err(format!("unknown kind {other}")),
    }
    let file = config_file().ok_or("cannot find your home folder")?;
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("cannot make {}: {e}", short(parent)))?;
    }
    fs::write(&file, format!("{}\n", dir.display()))
        .map_err(|e| format!("cannot write {}: {e}", short(&file)))?;
    // bin/whystack links with the real path, so the page compares links against the real path too.
    let dir = fs::canonicalize(&dir).map_err(|e| format!("cannot read {text}: {e}"))?;
    *ROOT.write().unwrap_or_else(|p| p.into_inner()) = Some(dir.clone());
    Ok(json!({ "repo": short(&dir) }).to_string())
}

fn clone(url: &str, dir: &Path) -> Result<(), String> {
    let dir = dir.to_str().ok_or("the folder path is not valid UTF-8")?;
    // "--" ends the options, so git reads the URL and the folder as a URL and a folder.
    git(&["clone", "--quiet", "--", url, dir], None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_urls() {
        assert_eq!(stack_name(Path::new("/x/My Stack")), "my-stack");
        assert_eq!(stack_name(Path::new("/x/.agents")), "agents");
        assert_eq!(stack_name(Path::new("/x/___")), "stack");
        assert!(git_url("https://github.com/a/b.git").is_ok());
        assert!(git_url("git@github.com:a/b.git").is_ok());
        assert!(git_url("--upload-pack=x").is_err());
        assert!(git_url("/local/path").is_err());
        assert!(git_url("https://a b").is_err());
    }

    #[test]
    fn skeleton_matches_the_folder() {
        // Every file in app/skeleton is in SKELETON, so the page and bin/whystack init make the same stack.
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../skeleton");
        let mut found = Vec::new();
        let mut todo = vec![root.clone()];
        while let Some(dir) = todo.pop() {
            for entry in fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    todo.push(path);
                } else {
                    found.push(
                        path.strip_prefix(&root)
                            .unwrap()
                            .to_string_lossy()
                            .into_owned(),
                    );
                }
            }
        }
        found.sort();
        let mut listed: Vec<String> = SKELETON.iter().map(|(p, _)| p.to_string()).collect();
        listed.sort();
        assert_eq!(found, listed);
    }
}
