use crate::repo;
use crate::setup::{home, root, short, stack};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

pub const TOOLS: [&str; 2] = ["claude", "codex"];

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

fn link_state(place: &Path, want: &Path) -> &'static str {
    let Ok(meta) = fs::symlink_metadata(place) else {
        return "missing";
    };
    if !meta.file_type().is_symlink() {
        return "file";
    }
    match fs::read_link(place) {
        Ok(target) if target == want && want.exists() => "ok",
        Ok(target) if target == want || !place.exists() => "broken",
        _ => "other",
    }
}

fn link_row(place: &Path, want: &Path) -> Value {
    let now = fs::read_link(place).ok().map(|t| short(&t));
    json!({ "place": short(place), "target": short(want), "now": now, "state": link_state(place, want) })
}

fn link_stack() -> Result<PathBuf, String> {
    let root = root()?;
    Ok(repo::main_clone(&root).unwrap_or(root))
}

fn on_path(tool: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|dirs| std::env::split_paths(&dirs).any(|dir| dir.join(tool).is_file()))
}

pub fn linked_roles() -> Result<Vec<String>, String> {
    linked_in("roles")
}

fn linked_in(kind: &str) -> Result<Vec<String>, String> {
    let stack = link_stack()?;
    let base = stack.join(kind);
    let shelf = stack.join(crate::shelf::SKILLS);
    let mut found = BTreeSet::new();
    for entry in fs::read_dir(home_dir()?.join(".agents/skills"))
        .into_iter()
        .flatten()
        .flatten()
    {
        let Ok(target) = fs::read_link(entry.path()) else {
            continue;
        };
        if let Some(folder) = target
            .strip_prefix(&base)
            .ok()
            .and_then(|rest| rest.iter().next())
        {
            found.insert(folder.to_string_lossy().into_owned());
        } else if kind == "roles" && target.starts_with(&shelf) {
            found.insert("core".to_string());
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
    let (root, stack) = (root()?, link_stack()?);
    let home = home_dir()?;
    let mut links: Vec<Value> = LINKS
        .iter()
        .filter(|(place, target)| {
            let want = stack.join(target);
            want.exists() || fs::read_link(home.join(place)).is_ok_and(|t| t == want)
        })
        .map(|(place, target)| link_row(&home.join(place), &stack.join(target)))
        .collect();
    if let Some(bin) = crate::setup::own_cli() {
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
        let folders = if kind == "roles" {
            crate::shelf::skill_dirs(&stack, &owner)
        } else {
            skill_folders(&stack.join(kind).join(&owner))
        };
        for folder in folders {
            let name = folder.file_name().unwrap_or_default();
            for dir in SKILL_DIRS {
                let mut row = link_row(&home.join(dir).join(name), &folder);
                row["role"] = json!(owner);
                skills.push(row);
            }
        }
    }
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

pub fn state_dir() -> Result<PathBuf, String> {
    if crate::setup::in_home() {
        return home_dir_of("state");
    }
    match std::env::var_os("XDG_STATE_HOME") {
        Some(dir) if !dir.is_empty() => Ok(PathBuf::from(dir).join("whystack")),
        _ => Ok(home_dir()?.join(".local/state/whystack")),
    }
}

fn home_dir_of(name: &str) -> Result<PathBuf, String> {
    crate::setup::whystack_home()
        .map(|dir| dir.join(name))
        .ok_or_else(|| "cannot find your home folder".to_string())
}

fn projects_dir() -> Result<PathBuf, String> {
    if crate::setup::in_home() {
        return home_dir_of("projects");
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
    role: String,
    state: PathBuf,
    worktree: Option<PathBuf>,
}

fn forget_gone_worktrees() {
    let Ok(entries) = projects_dir().and_then(|d| fs::read_dir(d).map_err(|e| e.to_string()))
    else {
        return;
    };
    let gone = entries.flatten().any(|entry| {
        let state = entry.path();
        state.join("worktree").is_file()
            && read_trimmed(&state.join("dir"))
                .is_some_and(|d| d.starts_with('/') && fs::symlink_metadata(&d).is_err())
    });
    if gone && let Ok(lock) = repo::stack_writer() {
        let _ = repo::whystack_held(&lock, &["status", "--quiet"]);
    }
}

pub(crate) fn mode_of(dir: &Path) -> Option<String> {
    projects()
        .ok()?
        .into_iter()
        .find(|p| p.dir == dir)
        .map(|p| p.role)
}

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
            let dir = PathBuf::from(read_trimmed(&state.join("dir"))?);
            let worktree = read_trimmed(&state.join("worktree"))
                .map(PathBuf::from)
                .or_else(|| repo::main_clone(&dir));
            Some(Project {
                dir,
                role,
                state,
                worktree,
            })
        })
        .collect();
    list.sort_by(|a, b| a.dir.cmp(&b.dir));
    Ok(list)
}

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
    forget_gone_worktrees();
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
                "exists": p.dir.is_dir(),
                "role": p.role,
                "claudeKeys": keys,
                "mcp": mcp,
                "codex": p.state.join("codex-file").is_file(),
                "picked": picked_mode(&p.dir),
                "worktree": p.worktree.as_deref().map(short),
            })
        })
        .collect();
    Ok(json!({ "projects": list, "roles": use_names()? }).to_string())
}

pub(crate) fn picked_mode(dir: &Path) -> String {
    let Ok(text) = fs::read_to_string(dir.join(".whystack/config.toml")) else {
        return String::new();
    };
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            break;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let key = ['"', '\'']
            .iter()
            .find_map(|q| key.strip_prefix(*q).and_then(|k| k.strip_suffix(*q)))
            .unwrap_or(key);
        if key == "mode" {
            let value = value.trim();
            return match value.chars().next() {
                Some(q @ ('"' | '\'')) => value[1..].split(q).next().unwrap_or("").to_string(),
                _ => value.split('#').next().unwrap_or("").trim().to_string(),
            };
        }
    }
    String::new()
}

pub fn use_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let (project, args) = mode_args(&value)?;
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let lock = repo::lock_for(&args)?;
    if value["check"].as_bool() == Some(true) {
        return repo::whystack_held(&lock, &args);
    }
    if let Some(seen) = value["stamp"].as_str()
        && !crate::modediff::same_as_preview(&project, seen, || dry_run(&lock, &args))?
    {
        return Ok(
            json!({ "ok": false, "stale": true, "output": crate::modediff::STALE }).to_string(),
        );
    }
    crate::modediff::record(&project, value["stamp"].as_str(), || {
        repo::whystack_held(&lock, &args)
    })
}

pub fn preview_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let (project, args) = mode_args(&value)?;
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    crate::modediff::preview(&project, || dry_run(&repo::lock_for(&args)?, &args))
}

fn dry_run(lock: &repo::RunLock, args: &[&str]) -> Result<(String, String), String> {
    let mut args = args.to_vec();
    args.insert(1, "--dry-run");
    match repo::whystack_split_held(lock, &args)? {
        (true, out, err) => Ok((out, err)),
        (false, _, err) => Err(err),
    }
}

fn mode_args(value: &Value) -> Result<(PathBuf, Vec<String>), String> {
    let dir = value["dir"].as_str().ok_or("dir is missing")?;
    let role = value["role"].as_str().ok_or("role is missing")?;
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

pub fn run_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    match value["command"].as_str() {
        Some("status") => repo::whystack(&["status"]),
        Some("log") => repo::whystack(&["log"]),
        Some("link") => repo::whystack(&["link"]),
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
