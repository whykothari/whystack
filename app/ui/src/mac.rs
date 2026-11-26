//! This computer: the links that `whystack link` made, the agent CLIs it needs, and the projects that `whystack mode` set up.

use crate::repo;
use crate::setup::{home, root, short, stack};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Only agent CLIs: the page reads PATH for installed agents and nothing else.
pub const TOOLS: [&str; 2] = ["claude", "codex"];

/// The fixed links of `whystack link`: the place on this computer, and the stack file that it points to.
const LINKS: [(&str, &str); 7] = [
    (".agents/AGENTS.md", "agents/AGENTS.md"),
    (".codex/AGENTS.md", "agents/AGENTS.md"),
    (".claude/CLAUDE.md", "agents/claude/CLAUDE.md"),
    (".agents/styles", "agents/styles"),
    (".claude/statusline.sh", "agents/claude/statusline.sh"),
    (".claude/keybindings.json", "agents/claude/keybindings.json"),
    (
        ".claude/hooks/privacy-guard.py",
        "agents/claude/hooks/privacy-guard.py",
    ),
];

const SKILL_DIRS: [&str; 2] = [".agents/skills", ".claude/skills"];

fn home_dir() -> Result<PathBuf, String> {
    home().ok_or_else(|| "cannot find your home folder".to_string())
}

/// ok: a link to the repo file. other: a link to some other place. file: a real file in the way. missing, broken.
fn link_state(place: &Path, want: &Path) -> &'static str {
    let Ok(meta) = fs::symlink_metadata(place) else {
        return "missing";
    };
    if !meta.file_type().is_symlink() {
        return "file";
    }
    match fs::read_link(place) {
        Ok(target) if target == want => {
            if want.exists() {
                "ok"
            } else {
                "broken"
            }
        }
        Ok(_) if !place.exists() => "broken",
        _ => "other",
    }
}

/// target is where whystack link wants the link to point. now is where it points today, or null for no link.
fn link_row(place: &Path, want: &Path) -> Value {
    let now = fs::read_link(place).ok().map(|t| short(&t));
    json!({ "place": short(place), "target": short(want), "now": now, "state": link_state(place, want) })
}

/// The repo that the links point into: the main clone when the repo is a worktree.
fn link_root() -> Result<PathBuf, String> {
    let root = root()?;
    Ok(repo::main_clone(&root).unwrap_or(root))
}

fn link_stack() -> Result<PathBuf, String> {
    let root = link_root()?;
    Ok(match crate::setup::stack_prefix(&root) {
        "" => root,
        prefix => root.join(prefix.trim_end_matches('/')),
    })
}

fn on_path(tool: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|dirs| std::env::split_paths(&dirs).any(|dir| dir.join(tool).is_file()))
}

/// The roles with a skill linked in ~/.agents/skills: core, or none. Older setups can still have more until the next link.
pub fn linked_roles() -> Result<Vec<String>, String> {
    linked_in("roles")
}

/// The folders under `<repo>/<kind>/` that have a skill linked in ~/.agents/skills.
fn linked_in(kind: &str) -> Result<Vec<String>, String> {
    let base = link_stack()?.join(kind);
    let mut found = BTreeSet::new();
    if let Ok(entries) = fs::read_dir(home_dir()?.join(".agents/skills")) {
        for entry in entries.flatten() {
            let Ok(target) = fs::read_link(entry.path()) else {
                continue;
            };
            if let Some(folder) = target
                .strip_prefix(&base)
                .ok()
                .and_then(|rest| rest.iter().next())
            {
                found.insert(folder.to_string_lossy().into_owned());
            }
        }
    }
    Ok(found.into_iter().collect())
}

fn skill_folders(role: &Path) -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = fs::read_dir(role.join("skills"))
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.join("SKILL.md").is_file())
                .collect()
        })
        .unwrap_or_default();
    folders.sort();
    folders
}

pub fn mac_json() -> Result<String, String> {
    let (root, link_root, stack) = (root()?, link_root()?, link_stack()?);
    let home = home_dir()?;
    // A stack can leave out a file, such as the status line or the privacy guard. whystack link then makes no
    // link for it, so the page expects none. A file of your own in that place is yours. An old link to the
    // file that is gone still shows, as broken.
    let mut links: Vec<Value> = LINKS
        .iter()
        .filter(|(place, target)| {
            let want = stack.join(target);
            want.exists() || fs::read_link(home.join(place)).is_ok_and(|t| t == want)
        })
        .map(|(place, target)| link_row(&home.join(place), &stack.join(target)))
        .collect();
    // The whystack repo links its own command. A stack repo of its own uses the installed one.
    let bin = link_root.join("app/bin/whystack");
    if bin.is_file() {
        links.push(link_row(&home.join(".local/bin/whystack"), &bin));
    }
    let mut styles: Vec<PathBuf> = fs::read_dir(stack.join("agents/styles"))
        .map(|e| {
            e.flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "md"))
                .collect()
        })
        .unwrap_or_default();
    styles.sort();
    for style in styles {
        let name = style.file_name().unwrap_or_default();
        links.push(link_row(
            &home.join(".claude/output-styles").join(name),
            &style,
        ));
    }

    let roles = linked_roles()?;
    let owners = roles
        .iter()
        .map(|role| ("roles", role.clone()))
        .chain(linked_in("tools")?.into_iter().map(|tool| ("tools", tool)));
    let mut skills = Vec::new();
    for (kind, owner) in owners {
        for folder in skill_folders(&stack.join(kind).join(&owner)) {
            let name = folder.file_name().unwrap_or_default();
            for dir in SKILL_DIRS {
                let mut row = link_row(&home.join(dir).join(name), &folder);
                row["role"] = json!(owner);
                skills.push(row);
            }
        }
    }
    // A broken link in a skill folder makes an agent fail to load skills, whoever made it.
    for dir in SKILL_DIRS {
        let Ok(entries) = fs::read_dir(home.join(dir)) else {
            continue;
        };
        for entry in entries.flatten() {
            let place = entry.path();
            let is_link = fs::symlink_metadata(&place).is_ok_and(|m| m.file_type().is_symlink());
            if is_link && !place.exists() {
                let target = fs::read_link(&place).unwrap_or_default();
                skills.push(json!({ "place": short(&place), "target": short(&target), "now": short(&target), "state": "broken", "role": "" }));
            }
        }
    }

    let tools: Vec<Value> = TOOLS
        .iter()
        .map(|tool| json!({ "name": tool, "found": on_path(tool) }))
        .collect();
    // A home with no git has no changes to count.
    let changed = if repo::is_git() {
        repo::lines(&repo::git(&["status", "--porcelain"])?).len()
    } else {
        0
    };
    Ok(json!({
        "repo": short(&root),
        "branch": repo::current_branch()?,
        "changed": changed,
        "roles": roles,
        "links": links,
        "skills": skills,
        "tools": tools,
    })
    .to_string())
}

// --- Projects -------------------------------------------------------------

/// Machine files: state/ in the whystack home, else ~/.local/state/whystack, as in bin/whystack.
pub fn state_dir() -> Result<PathBuf, String> {
    if crate::setup::in_home() {
        return Ok(root()?.join("state"));
    }
    match std::env::var_os("XDG_STATE_HOME") {
        Some(dir) if !dir.is_empty() => Ok(PathBuf::from(dir).join("whystack")),
        _ => Ok(home_dir()?.join(".local/state/whystack")),
    }
}

/// What whystack keeps to undo each project's mode: projects/ in the whystack home, else the older use/ folder.
fn projects_dir() -> Result<PathBuf, String> {
    if crate::setup::in_home() {
        return Ok(root()?.join("projects"));
    }
    Ok(state_dir()?.join("use"))
}

fn read_trimmed(path: &Path) -> Option<String> {
    fs::read_to_string(path)
        .ok()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
}

struct Project {
    dir: PathBuf,
    guessed: bool,
    role: String,
    state: PathBuf,
}

/// The projects that `whystack mode` set up. Older state folders have no dir file, so the path comes from the folder name.
fn projects() -> Result<Vec<Project>, String> {
    let Ok(entries) = fs::read_dir(projects_dir()?) else {
        return Ok(Vec::new());
    };
    let mut list: Vec<Project> = entries
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|entry| {
            let state = entry.path();
            let role = read_trimmed(&state.join("name"))?;
            let (dir, guessed) = match read_trimmed(&state.join("dir")) {
                Some(dir) => (PathBuf::from(dir), false),
                None => (
                    PathBuf::from(entry.file_name().to_string_lossy().replace('_', "/")),
                    true,
                ),
            };
            // A worktree is part of its main project, so it gets no row of its own.
            if repo::main_clone(&dir).is_some() {
                return None;
            }
            Some(Project {
                dir,
                guessed,
                role,
                state,
            })
        })
        .collect();
    list.sort_by(|a, b| a.dir.cmp(&b.dir));
    Ok(list)
}

/// Each role and sub-role that `whystack mode` takes: the name of each config file.
pub fn use_names() -> Result<Vec<String>, String> {
    let mut names = BTreeSet::new();
    for role in fs::read_dir(stack()?.join("roles"))
        .map_err(|e| format!("cannot read roles: {e}"))?
        .flatten()
    {
        let Ok(configs) = fs::read_dir(role.path().join("config")) else {
            continue;
        };
        for config in configs.flatten() {
            let path = config.path();
            if let Some(stem) = path
                .file_stem()
                .filter(|_| path.extension().is_some_and(|x| x == "toml"))
            {
                names.insert(stem.to_string_lossy().into_owned());
            }
        }
    }
    Ok(names.into_iter().collect())
}

pub fn projects_json() -> Result<String, String> {
    let list: Vec<Value> = projects()?
        .iter()
        .map(|p| {
            let keys: Value = read_trimmed(&p.state.join("claude-keys"))
                .and_then(|t| serde_json::from_str(&t).ok())
                .unwrap_or(json!([]));
            let mcp: Vec<String> = read_trimmed(&p.state.join("claude-mcp"))
                .map(|t| t.lines().map(str::to_string).collect())
                .unwrap_or_default();
            json!({
                "dir": short(&p.dir),
                "name": p.dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                "guessed": p.guessed,
                "exists": p.dir.is_dir(),
                "role": p.role,
                "claudeKeys": keys,
                "mcp": mcp,
                "codex": p.state.join("codex-file").is_file(),
                "picked": picked_mode(&p.dir),
            })
        })
        .collect();
    Ok(json!({ "projects": list, "roles": use_names()? }).to_string())
}

/// The mode that `<dir>/.whystack/config.toml` picks: the value of its top-level `mode` line, or "".
/// whystack mode applies the pick. The page shows a pick that differs from the applied mode.
fn picked_mode(dir: &Path) -> String {
    let Ok(text) = fs::read_to_string(dir.join(".whystack/config.toml")) else {
        return String::new();
    };
    for line in text.lines() {
        let line = line.trim();
        // The top-level keys come before the first table.
        if line.starts_with('[') {
            break;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        // A key can be bare or quoted: mode, "mode", or 'mode'.
        let key = key.trim();
        let key = ['"', '\'']
            .iter()
            .find_map(|q| key.strip_prefix(*q).and_then(|k| k.strip_suffix(*q)))
            .unwrap_or(key);
        if key == "mode" {
            // A quoted value ends at its closing quote, so a comment after it stays out.
            let value = value.trim();
            return match value.chars().next() {
                Some(q @ ('"' | '\'')) => value[1..].split(q).next().unwrap_or("").to_string(),
                _ => value.split('#').next().unwrap_or("").trim().to_string(),
            };
        }
    }
    String::new()
}

/// Runs `whystack mode <name> <dir>` for a project that whystack already knows, or a project in a workspace,
/// with a mode that the stack has.
/// With "yesFor": the sum that the check printed, it adds --yes-for, so whystack applies the keys of a project file
/// from someone else, but only when the files are the same as at the check.
/// With "check": true it adds --check, so whystack names each file to approve and changes nothing.
/// With "onlyMode": true it adds --only-mode, so the agents get the mode without the other settings of the project file.
pub fn use_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let (project, args) = mode_args(&value)?;
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    // One lock for the stamp check and the run, so no other writer changes a file between them.
    let lock = repo::lock_for(&args)?;
    // The Apply page runs the check when it opens, so it asks for each approval before Apply.
    if value["check"].as_bool() == Some(true) {
        return repo::whystack_held(&lock, &args);
    }
    // After a preview, Apply runs only when it makes the change that the preview showed.
    if let Some(seen) = value["stamp"].as_str()
        && !crate::modediff::same_as_preview(&project, seen, || dry_run(&lock, &args))?
    {
        return Ok(
            json!({ "ok": false, "stale": true, "output": crate::modediff::STALE }).to_string(),
        );
    }
    // The page shows the diff of this run on the project page.
    crate::modediff::record(&project, value["stamp"].as_str(), || {
        repo::whystack_held(&lock, &args)
    })
}

/// The diff that `use_json` with the same body would make, from `whystack mode --dry-run`, which writes nothing.
/// The Apply page shows it before Apply.
pub fn preview_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let (project, args) = mode_args(&value)?;
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    crate::modediff::preview(&project, || dry_run(&repo::lock_for(&args)?, &args))
}

/// `whystack mode --dry-run` with the arguments of a real run: the JSON lines of the files, and the messages.
fn dry_run(lock: &repo::RunLock, args: &[&str]) -> Result<(String, String), String> {
    let mut args = args.to_vec();
    args.insert(1, "--dry-run");
    match repo::whystack_split_held(lock, &args)? {
        (true, out, err) => Ok((out, err)),
        (false, _, err) => Err(err),
    }
}

/// The project and the arguments of `whystack mode` for a body of api/use.
fn mode_args(value: &Value) -> Result<(PathBuf, Vec<String>), String> {
    let dir = value["dir"].as_str().ok_or("dir is missing")?;
    let role = value["role"].as_str().ok_or("role is missing")?;
    // A project that whystack knows, or a project in a workspace that gets its first mode.
    let project = project_dir(dir).or_else(|known| {
        crate::workspace::workspace_project(dir).map_err(|e| format!("{known}, and {e}"))
    })?;
    if role != "none" && !use_names()?.iter().any(|n| n == role) {
        return Err(format!("no mode named {role}"));
    }
    let full = project.display().to_string();
    if value["check"].as_bool() == Some(true) {
        return Ok((
            project,
            vec!["mode".into(), "--check".into(), role.into(), full],
        ));
    }
    let yes_for = match &value["yesFor"] {
        Value::Null => None,
        Value::String(sum) if !sum.is_empty() && sum.chars().all(|c| c.is_ascii_hexdigit()) => {
            Some(sum.as_str())
        }
        _ => return Err("yesFor is not the sum from the check".into()),
    };
    // mcpOff: the MCP servers from outside the stack that agents leave off in this project. whystack mode keeps
    // the list in the project file. No list leaves the file as it is.
    let off = match &value["mcpOff"] {
        Value::Null => None,
        Value::Array(names)
            if names
                .iter()
                .all(|n| n.as_str().is_some_and(|s| !s.is_empty())) =>
        {
            Some(Value::Array(names.clone()).to_string())
        }
        _ => return Err("mcpOff is not a list of server names".into()),
    };
    let mut args = vec!["mode".to_string()];
    if value["onlyMode"].as_bool() == Some(true) {
        args.push("--only-mode".into());
    } else if let Some(sum) = yes_for {
        args.extend(["--yes-for".to_string(), sum.to_string()]);
    }
    args.extend([role.to_string(), full]);
    if let Some(off) = off {
        args.extend(["--mcp-off".to_string(), off]);
    }
    Ok((project, args))
}

/// The full path of a project that whystack already knows, from the short path that the page shows.
pub fn project_dir(dir: &str) -> Result<PathBuf, String> {
    let project = projects()?
        .into_iter()
        .find(|p| short(&p.dir) == dir)
        .ok_or_else(|| format!("whystack does not know the project {dir}"))?;
    if !project.dir.is_dir() {
        return Err(format!("{dir} is not on this computer any more"));
    }
    Ok(project.dir)
}

/// The commands that the page can run. Only link changes files, and the page asks before it runs it.
pub fn run_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    match value["command"].as_str() {
        Some("status") => repo::whystack(&["status"]),
        Some("log") => repo::whystack(&["log"]),
        // The computer gets core only, so link needs no roles. In a worktree, the main clone's whystack points the links
        // into the main clone, never into the worktree.
        Some("link") => match link_root()?.join("app/bin/whystack") {
            cli if link_root()? != root()? && cli.is_file() => repo::whystack_with(&cli, &["link"]),
            _ => repo::whystack(&["link"]),
        },
        _ => Err("unknown command".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::{link_row, picked_mode};
    use std::fs;

    #[test]
    fn link_row_sends_where_the_link_points_now() {
        let dir = std::env::temp_dir().join(format!("whystack-link-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (want, other, place) = (dir.join("want"), dir.join("other"), dir.join("place"));
        fs::write(&want, "").unwrap();
        fs::write(&other, "").unwrap();

        let row = link_row(&place, &want);
        assert_eq!(row["state"], "missing");
        assert!(row["now"].is_null());

        std::os::unix::fs::symlink(&other, &place).unwrap();
        let row = link_row(&place, &want);
        assert_eq!(row["state"], "other");
        assert_eq!(row["now"], other.display().to_string());
        assert_eq!(row["target"], want.display().to_string());

        fs::remove_file(&place).unwrap();
        std::os::unix::fs::symlink(&want, &place).unwrap();
        assert_eq!(link_row(&place, &want)["now"], want.display().to_string());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn picked_mode_reads_the_top_level_key() {
        let dir = std::env::temp_dir().join(format!("whystack-pick-{}", std::process::id()));
        fs::create_dir_all(dir.join(".whystack")).unwrap();
        let file = dir.join(".whystack/config.toml");
        for (text, want) in [
            ("mode = \"design\" # mine\n", "design"),
            ("mode = 'design'\n", "design"),
            ("\"mode\" = \"design\"\n", "design"),
            ("'mode' = 'design'\n", "design"),
            ("modes = \"x\"\n", ""),
            ("# a note\n[codex]\nmode = \"weird\"\n", ""),
            ("mode = none # bare\n", "none"),
        ] {
            fs::write(&file, text).unwrap();
            assert_eq!(picked_mode(&dir), want, "{text}");
        }
        fs::remove_dir_all(&dir).unwrap();
    }
}
