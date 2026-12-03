use crate::edit::{
    add_to_list, check_name, make_dir, no_links, own_config, parse, skill_folder, stack_lock,
    text_of,
};
use crate::shelf::SKILLS;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_FILES: usize = 200;
const MAX_BYTES: usize = 4 * 1024 * 1024;
const BASE64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

type Files = Vec<(String, Vec<u8>)>;

fn front_name(text: &str) -> Option<String> {
    let head = text.strip_prefix("---")?;
    let end = head.find("\n---")?;
    head[..end]
        .lines()
        .find_map(|line| line.strip_prefix("name:"))
        .map(|name| name.trim().trim_matches(['"', '\'']).to_string())
        .filter(|name| !name.is_empty())
}

fn safe_path(path: &str) -> Result<(), String> {
    let parts: Vec<&str> = path.split('/').collect();
    let ok = parts.len() <= 8
        && parts.iter().all(|part| {
            !part.is_empty()
                && *part != "."
                && *part != ".."
                && part
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "._- ".contains(c))
        });
    if ok {
        Ok(())
    } else {
        Err(format!("{path} is not a safe file name"))
    }
}

fn decode(text: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let (mut buf, mut bits) = (0u32, 0);
    for c in text
        .bytes()
        .filter(|c| !c.is_ascii_whitespace() && *c != b'=')
    {
        let value = BASE64
            .iter()
            .position(|&b| b == c)
            .ok_or("a file is not valid base64")?;
        buf = (buf << 6) | value as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }
    Ok(out)
}

fn check_size(files: &Files) -> Result<(), String> {
    let bytes: usize = files.iter().map(|(_, b)| b.len()).sum();
    if files.len() > MAX_FILES || bytes > MAX_BYTES {
        return Err(format!(
            "a skill can have at most {MAX_FILES} files and {} MB",
            MAX_BYTES / 1024 / 1024
        ));
    }
    Ok(())
}

fn place(owner: &str, name: &str, files: &Files) -> Result<String, String> {
    check_name(name)?;
    check_size(files)?;
    if !files.iter().any(|(path, _)| path == "SKILL.md") {
        return Err("the skill has no SKILL.md at its top".to_string());
    }
    for (path, _) in files {
        safe_path(path)?;
    }
    let _lock = stack_lock()?;
    let folder = skill_folder(owner, name)?;
    let config = own_config(owner);
    let shelf = owner == SKILLS || config.is_some();
    if folder.exists() {
        let holder = if shelf {
            format!("{SKILLS}/")
        } else {
            owner.to_string()
        };
        return Err(format!("{holder} already has a skill named {name}"));
    }
    if let Some((path, full)) = &config
        && !full.is_file()
    {
        return Err(format!("{path} does not exist"));
    }
    make_dir(&folder)?;
    let written = files.iter().try_for_each(|(path, bytes)| {
        let full = folder.join(path);
        if let Some(parent) = full.parent() {
            make_dir(parent)?;
        }
        no_links(&full)?;
        fs::write(&full, bytes).map_err(|e| format!("cannot write {path}: {e}"))
    });
    let written = written.and_then(|()| match &config {
        Some((path, full)) => add_to_list(full, path, "skills", name),
        None => Ok(()),
    });
    if let Err(error) = written {
        let _ = fs::remove_dir_all(&folder);
        return Err(error);
    }
    let owner = if shelf { SKILLS } else { owner };
    Ok(json!({ "ok": true, "owner": owner, "name": name }).to_string())
}

fn source_url(source: &str) -> Result<(String, Option<String>), String> {
    let words: Vec<&str> = source.split_whitespace().collect();
    let start = words.iter().position(|w| *w == "add").map_or(0, |i| i + 1);
    let mut skill = None;
    let mut repo = None;
    let mut rest = words[start..].iter();
    while let Some(word) = rest.next() {
        if let Some(name) = word.strip_prefix("--skill=") {
            skill = Some(name.to_string());
        } else if *word == "--skill" || *word == "-s" {
            skill = rest.next().map(|s| s.to_string());
        } else if !word.starts_with('-') && repo.is_none() {
            repo = Some(*word);
        }
    }
    let repo = repo.ok_or("paste owner/repo, a github.com link, or an npx skills add command")?;
    let path = repo
        .strip_prefix("https://github.com/")
        .or_else(|| repo.strip_prefix("github.com/"))
        .unwrap_or(repo);
    let mut parts = path.split('/');
    let (Some(owner), Some(name)) = (parts.next(), parts.next()) else {
        return Err(format!("{repo} is not owner/repo or a github.com link"));
    };
    let name = name.trim_end_matches(".git");
    let ok = |part: &str| {
        !part.is_empty()
            && !part.starts_with('.')
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
    };
    if !ok(owner) || !ok(name) || (repo.contains("://") && !repo.starts_with("https://github.com/"))
    {
        return Err(format!("{repo} is not owner/repo or a github.com link"));
    }
    Ok((format!("https://github.com/{owner}/{name}.git"), skill))
}

fn walk(dir: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() && entry.file_name() != ".git" {
            walk(&entry.path(), found);
        } else if kind.is_file() {
            found.push(entry.path());
        }
    }
}

fn find_skills(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut files = Vec::new();
    walk(dir, &mut files);
    files
        .into_iter()
        .filter(|f| f.file_name().is_some_and(|n| n == "SKILL.md"))
        .filter_map(|f| {
            let folder = f.parent()?.to_path_buf();
            let name = fs::read_to_string(&f)
                .ok()
                .and_then(|t| front_name(&t))
                .or_else(|| Some(folder.file_name()?.to_string_lossy().into_owned()))?;
            Some((name, folder))
        })
        .collect()
}

fn read_tree(dir: &Path) -> Result<Files, String> {
    let mut paths = Vec::new();
    walk(dir, &mut paths);
    if paths.len() > MAX_FILES {
        return Err(format!("a skill can have at most {MAX_FILES} files"));
    }
    paths
        .iter()
        .map(|path| {
            let rel = path
                .strip_prefix(dir)
                .map_err(|e| e.to_string())?
                .to_string_lossy()
                .replace('\\', "/");
            let bytes = fs::read(path).map_err(|e| format!("cannot read {rel}: {e}"))?;
            Ok((rel, bytes))
        })
        .collect()
}

fn from_git(owner: &str, source: &str, picked: Option<&str>) -> Result<String, String> {
    let (url, skill) = source_url(source)?;
    let want = picked.filter(|p| !p.is_empty()).or(skill.as_deref());
    let at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let tmp = std::env::temp_dir().join(format!("whystack-add-{}-{at}", std::process::id()));
    let result = (|| {
        let out = Command::new("git")
            .args(["clone", "--depth", "1", "--quiet", &url])
            .arg(&tmp)
            .env("GIT_TERMINAL_PROMPT", "0")
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("cannot run git: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "cannot read {url}: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        let found = find_skills(&tmp);
        let chosen = match want {
            Some(w) => found
                .iter()
                .find(|(name, dir)| name == w || dir.file_name().is_some_and(|n| n == w)),
            None if found.len() == 1 => found.first(),
            None => None,
        };
        let Some((name, dir)) = chosen else {
            if found.is_empty() {
                return Err(format!("{url} has no SKILL.md"));
            }
            if let Some(w) = want {
                return Err(format!("{url} has no skill named {w}"));
            }
            let mut names: Vec<&String> = Vec::new();
            for (name, _) in &found {
                if !names.contains(&name) {
                    names.push(name);
                }
            }
            return Ok(json!({ "choices": names }).to_string());
        };
        place(owner, name, &read_tree(dir)?)
    })();
    let _ = fs::remove_dir_all(&tmp);
    result
}

fn uploaded(value: &Value) -> Result<Files, String> {
    let list = value["files"].as_array().ok_or("files is missing")?;
    if list.len() > MAX_FILES {
        return Err(format!("a skill can have at most {MAX_FILES} files"));
    }
    list.iter()
        .map(|file| {
            let path = text_of(file, "path")?.to_string();
            safe_path(&path)?;
            Ok((path, decode(text_of(file, "data")?)?))
        })
        .collect()
}

pub fn add_skill_json(body: &str) -> Result<String, String> {
    let value = parse(body)?;
    let owner = text_of(&value, "owner")?;
    match text_of(&value, "way")? {
        "text" => {
            let text = text_of(&value, "text")?;
            let name = front_name(text).ok_or("SKILL.md needs a name: line in its front matter")?;
            place(
                owner,
                &name,
                &vec![("SKILL.md".to_string(), text.as_bytes().to_vec())],
            )
        }
        "files" => {
            let files = uploaded(&value)?;
            check_size(&files)?;
            let named = files
                .iter()
                .find(|(path, _)| path == "SKILL.md")
                .and_then(|(_, bytes)| front_name(&String::from_utf8_lossy(bytes)));
            let name = named
                .or_else(|| value["name"].as_str().map(str::to_string))
                .ok_or("SKILL.md needs a name: line in its front matter")?;
            place(owner, &name, &files)
        }
        "git" => from_git(owner, text_of(&value, "source")?, value["skill"].as_str()),
        other => Err(format!("{other} is not a way to add a skill")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_skills_add_command() {
        let (url, skill) =
            source_url("npx skills add vercel-labs/skills --skill find-skills").unwrap();
        assert_eq!(url, "https://github.com/vercel-labs/skills.git");
        assert_eq!(skill.as_deref(), Some("find-skills"));
        let (url, skill) = source_url("https://github.com/a/b.git").unwrap();
        assert_eq!(url, "https://github.com/a/b.git");
        assert_eq!(skill, None);
        assert!(source_url("https://evil.example/a/b").is_err());
        assert!(source_url("a/../b").is_err());
        assert!(source_url("npx skills add").is_err());
    }

    #[test]
    fn decodes_base64_and_reads_front_matter() {
        assert_eq!(decode("aGVsbG8=").unwrap(), b"hello");
        assert_eq!(decode("aGk").unwrap(), b"hi");
        assert_eq!(
            front_name("---\nname: \"my-skill\"\ndescription: x\n---\nbody").as_deref(),
            Some("my-skill")
        );
        assert_eq!(front_name("# no front matter"), None);
        assert!(safe_path("references/a.md").is_ok());
        assert!(safe_path("../a.md").is_err());
        assert!(safe_path("/a.md").is_err());
    }

    #[test]
    fn finds_the_skills_in_a_repo() {
        let dir = std::env::temp_dir().join(format!("whystack-addskill-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("skills/a/references")).unwrap();
        fs::create_dir_all(dir.join("skills/b")).unwrap();
        fs::create_dir_all(dir.join(".git")).unwrap();
        fs::write(dir.join("skills/a/SKILL.md"), "---\nname: alpha\n---\n").unwrap();
        fs::write(dir.join("skills/a/references/r.md"), "r").unwrap();
        fs::write(dir.join("skills/b/SKILL.md"), "no front matter").unwrap();
        fs::write(dir.join(".git/SKILL.md"), "x").unwrap();
        let found = find_skills(&dir);
        let names: Vec<&str> = found.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["alpha", "b"]);
        let files = read_tree(&found[0].1).unwrap();
        let paths: Vec<&str> = files.iter().map(|(p, _)| p.as_str()).collect();
        assert_eq!(paths, ["SKILL.md", "references/r.md"]);
        let _ = fs::remove_dir_all(&dir);
    }
}
