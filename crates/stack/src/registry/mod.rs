mod refresh;
mod role_copies;

pub use refresh::*;
pub use role_copies::*;

use std::fs;
use std::path::{Path, PathBuf};

pub const SKILLS: &str = "skills-registry";
pub const MCP: &str = "mcp-registry";

pub fn on(stack: &Path) -> bool {
    stack.join(SKILLS).is_dir()
}

pub fn safe(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('.') && name.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

pub fn names_in(text: &str, key: &str) -> Vec<String> {
    toml::from_str::<toml::Table>(text)
        .ok()
        .and_then(|t| {
            t.get(key)
                .and_then(toml::Value::as_array)
                .map(|a| a.iter().filter_map(|v| v.as_str()).filter(|n| safe(n)).map(str::to_string).collect())
        })
        .unwrap_or_default()
}

pub fn add_names(out: &mut Vec<String>, names: Vec<String>) {
    for name in names {
        if !out.contains(&name) {
            out.push(name);
        }
    }
}

pub fn mode_path(role: &str, mode: &str) -> String {
    format!("roles/{role}/{mode}/{mode}.toml")
}

pub fn config_files(stack: &Path, role: &str) -> Vec<PathBuf> {
    let dir = stack.join("roles").join(role);
    let own = dir.join(role).join(format!("{role}.toml"));
    let mut files: Vec<PathBuf> = fs::read_dir(&dir)
        .map(|e| {
            e.flatten()
                .map(|e| {
                    let mode = e.file_name().to_string_lossy().into_owned();
                    e.path().join(format!("{mode}.toml"))
                })
                .filter(|p| p.is_file() && *p != own)
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    if own.is_file() {
        files.insert(0, own);
    }
    files
}

pub fn listed(stack: &Path, role: &str) -> Vec<String> {
    let mut out = Vec::new();
    for file in config_files(stack, role) {
        add_names(&mut out, names_in(&fs::read_to_string(&file).unwrap_or_default(), "skills"));
    }
    out
}

pub fn mode_listed(config: &Path, key: &str) -> Vec<String> {
    names_in(&fs::read_to_string(config).unwrap_or_default(), key)
}

pub fn skill_dirs(stack: &Path, role: &str) -> Vec<PathBuf> {
    if on(stack) {
        return listed(stack, role)
            .into_iter()
            .map(|name| stack.join(SKILLS).join(name))
            .filter(|dir| dir.join("SKILL.md").is_file())
            .collect();
    }
    let mut dirs: Vec<PathBuf> = config_files(stack, role)
        .iter()
        .filter_map(|file| fs::read_dir(file.with_file_name("skills")).ok())
        .flat_map(|e| e.flatten().map(|e| e.path()))
        .filter(|p| p.join("SKILL.md").is_file())
        .collect();
    dirs.sort();
    dirs
}

pub fn real_path(stack: &Path, path: &str) -> String {
    let parts: Vec<&str> = path.split('/').collect();
    match parts.as_slice() {
        ["roles", _, _, "skills", skill, rest @ ..] if on(stack) => [&[SKILLS, *skill][..], rest].concat().join("/"),
        _ => path.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_only_safe_names() {
        let names = names_in("skills = [\"a\", \"../b\", \".c\", \"d-1\"]\n", "skills");
        assert_eq!(names, vec!["a", "d-1"]);
    }

    #[test]
    fn maps_a_role_skill_to_the_registry() {
        let dir = std::env::temp_dir().join(format!("whystack-registry-{}", std::process::id()));
        fs::create_dir_all(dir.join(SKILLS)).unwrap();
        assert_eq!(real_path(&dir, "roles/r/r/skills/x/SKILL.md"), "skills-registry/x/SKILL.md");
        assert_eq!(real_path(&dir, "roles/r/r/r.toml"), "roles/r/r/r.toml");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn lists_the_own_mode_first() {
        let dir = std::env::temp_dir().join(format!("whystack-configs-{}", std::process::id()));
        for mode in ["r", "a", "z"] {
            fs::create_dir_all(dir.join(format!("roles/r/{mode}"))).unwrap();
            fs::write(dir.join(mode_path("r", mode)), format!("skills = [\"{mode}\"]\n")).unwrap();
        }
        fs::create_dir_all(dir.join("roles/r/empty")).unwrap();
        assert_eq!(listed(&dir, "r"), ["r", "a", "z"]);
        fs::remove_dir_all(&dir).unwrap();
    }
}
