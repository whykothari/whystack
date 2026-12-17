use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use whystack_base::whystack_folders::home_dir;
use whystack_stack::find_stack::{root, short};
use whystack_stack::registry::PLUGINS;
use whystack_stack::repo;

pub const TOOLS: [&str; 2] = ["claude", "codex"];

pub const LINKS: [(&str, &str); 7] = [
    (".agents/AGENTS.md", "agents/AGENTS.md"),
    (".codex/AGENTS.md", "agents/AGENTS.md"),
    (".claude/CLAUDE.md", "agents/claude/CLAUDE.md"),
    (".agents/styles", "agents/styles"),
    (".claude/statusline.sh", "agents/claude/statusline.sh"),
    (".claude/keybindings.json", "agents/claude/keybindings.json"),
    (".claude/hooks/privacy-guard.py", "agents/claude/hooks/privacy-guard.py"),
];

pub const SKILL_DIRS: [&str; 2] = [".agents/skills", ".claude/skills"];
pub fn link_state(place: &Path, want: &Path) -> &'static str {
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

pub fn link_row(place: &Path, want: &Path) -> Value {
    let now = fs::read_link(place).ok().map(|t| short(&t));
    json!({ "place": short(place), "target": short(want), "now": now, "state": link_state(place, want) })
}

pub fn link_stack() -> Result<PathBuf, String> {
    let root = root()?;
    Ok(repo::main_clone(&root).unwrap_or(root))
}

pub fn on_path(tool: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|dirs| std::env::split_paths(&dirs).any(|dir| dir.join(tool).is_file()))
}

pub fn linked_roles() -> Result<Vec<String>, String> {
    linked_in("roles")
}

pub fn linked_in(kind: &str) -> Result<Vec<String>, String> {
    let stack = link_stack()?;
    let base = stack.join(kind);
    let registry = stack.join(whystack_stack::registry::SKILLS);
    let mut found = BTreeSet::new();
    for entry in fs::read_dir(home_dir()?.join(".agents/skills")).into_iter().flatten().flatten() {
        let Ok(target) = fs::read_link(entry.path()) else {
            continue;
        };
        if let Some(folder) = target.strip_prefix(&base).ok().and_then(|rest| rest.iter().next()) {
            found.insert(folder.to_string_lossy().into_owned());
        } else if kind == "roles" && target.starts_with(&registry) {
            found.insert("core".to_string());
        }
    }
    Ok(found.into_iter().collect())
}

pub fn skill_folders(role: &Path) -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = fs::read_dir(role.join("skills"))
        .map(|entries| entries.flatten().map(|e| e.path()).filter(|p| p.join("SKILL.md").is_file()).collect())
        .unwrap_or_default();
    folders.sort();
    folders
}

pub fn machine_json() -> Result<String, String> {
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
    if let Some(bin) = whystack_stack::find_stack::own_cli() {
        if let Some(mcp) = whystack_stack::find_stack::clone_mcp(&bin) {
            links.push(link_row(&home.join(".local/bin/whystack-mcp"), &mcp));
        }
        links.push(link_row(&home.join(".local/bin/whystack"), &bin));
    }
    let mut styles: Vec<PathBuf> = fs::read_dir(stack.join("agents/styles"))
        .map(|e| e.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "md")).collect())
        .unwrap_or_default();
    styles.sort();
    for style in styles {
        let name = style.file_name().unwrap_or_default();
        links.push(link_row(&home.join(".claude/output-styles").join(name), &style));
    }

    let roles = linked_roles()?;
    let owners = roles
        .iter()
        .map(|role| ("roles", role.clone()))
        .chain(linked_in(PLUGINS)?.into_iter().map(|tool| (PLUGINS, tool)));
    let mut skills = Vec::new();
    for (kind, owner) in owners {
        let folders = if kind == "roles" {
            whystack_stack::registry::skill_dirs(&stack, &owner)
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

    let tools: Vec<Value> = TOOLS.iter().map(|tool| json!({ "name": tool, "found": on_path(tool) })).collect();
    let changed = if repo::is_git() { repo::lines(&repo::git(&["status", "--porcelain"])?).len() } else { 0 };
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

#[cfg(test)]
mod tests {
    use super::link_row;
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
}
