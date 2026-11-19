//! Basic checks of the stack files at any reference, with the line of each problem.
//! On the working tree it adds the problems that `bin/whystack check` finds, such as links and marketplaces.

use crate::repo::{self, WORKTREE};
use serde_json::{Value, json};
use std::collections::HashMap;
use yaml_rust2::YamlLoader;

const MAX_DESCRIPTION: usize = 1024;
const MAX_SKILL_LINES: usize = 500;

struct Problem {
    path: String,
    line: usize,
    message: String,
    source: &'static str,
}

fn lintable(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    name == "SKILL.md"
        || [".json", ".toml", ".yaml", ".yml"]
            .iter()
            .any(|ext| name.ends_with(ext))
}

/// The 1-based line of a byte offset.
fn line_at(text: &str, offset: usize) -> usize {
    text.as_bytes()[..offset.min(text.len())]
        .iter()
        .filter(|b| **b == b'\n')
        .count()
        + 1
}

fn first_line(message: &str) -> String {
    message.lines().next().unwrap_or(message).trim().to_string()
}

fn parse_problem(path: &str, text: &str) -> Option<(usize, String)> {
    if path.ends_with(".json") {
        let error = serde_json::from_str::<Value>(text).err()?;
        return Some((error.line().max(1), format!("JSON: {error}")));
    }
    if path.ends_with(".toml") {
        let error = text.parse::<toml::Table>().err()?;
        let line = error.span().map_or(1, |span| line_at(text, span.start));
        return Some((line, format!("TOML: {}", first_line(error.message()))));
    }
    if path.ends_with(".yaml") || path.ends_with(".yml") {
        let error = YamlLoader::load_from_str(text).err()?;
        return Some((
            error.marker().line().max(1),
            format!("YAML: {}", error.info()),
        ));
    }
    None
}

/// The front matter of a SKILL.md, which starts on line 2.
fn front_matter(text: &str) -> Option<&str> {
    let rest = text.strip_prefix("---\n")?;
    let end = rest.find("\n---")?;
    Some(&rest[..end + 1])
}

fn key_line(text: &str, key: &str) -> usize {
    text.lines()
        .position(|line| line.starts_with(&format!("{key}:")))
        .map_or(1, |i| i + 1)
}

/// The rules of `bin/whystack check` for one skill, so a branch gets them too. The working tree gets them from the check.
fn skill_problems(path: &str, text: &str, files: &HashMap<&str, &str>, out: &mut Vec<Problem>) {
    let mut add = |line: usize, message: String| {
        out.push(Problem {
            path: path.to_string(),
            line,
            message,
            source: "lint",
        })
    };
    let folder = path.trim_end_matches("/SKILL.md");
    let skill = folder.rsplit('/').next().unwrap_or(folder);
    let Some(front) = front_matter(text) else {
        add(
            1,
            "front matter is missing: start the file with --- and end it with ---".into(),
        );
        return;
    };
    let meta = match YamlLoader::load_from_str(front) {
        Ok(docs) => docs.into_iter().next(),
        Err(error) => {
            add(
                error.marker().line() + 1,
                format!("front matter YAML: {}", error.info()),
            );
            return;
        }
    };
    let get = |key: &str| {
        meta.as_ref()
            .and_then(|m| m[key].as_str().map(str::to_string))
    };
    let lines = text.lines().count();
    if get("name").as_deref() != Some(skill) {
        add(
            key_line(text, "name"),
            format!("name must match the folder name {skill}"),
        );
    }
    match get("description") {
        None => add(
            key_line(text, "description"),
            "description is missing".into(),
        ),
        Some(d) if d.chars().count() > MAX_DESCRIPTION => add(
            key_line(text, "description"),
            format!("description is longer than {MAX_DESCRIPTION} characters"),
        ),
        Some(_) => {}
    }
    if lines > MAX_SKILL_LINES {
        add(
            MAX_SKILL_LINES + 1,
            format!("SKILL.md is longer than {MAX_SKILL_LINES} lines; move detail to references/"),
        );
    }
    let claude_on_call = meta
        .as_ref()
        .and_then(|m| m["disable-model-invocation"].as_bool())
        .unwrap_or(false);
    let yaml = files
        .get(format!("{folder}/agents/openai.yaml").as_str())
        .copied()
        .unwrap_or("");
    let codex_on_call = yaml.lines().any(|line| {
        let line = line.trim().replace(' ', "");
        line == "allow_implicit_invocation:false"
    });
    if claude_on_call != codex_on_call {
        add(
            key_line(text, "disable-model-invocation"),
            "Claude and Codex load it differently; set both disable-model-invocation and agents/openai.yaml".into(),
        );
    }
}

/// Problems from `bin/whystack check`. Each line is "whystack: <path>: <problem>".
fn check_problems(out: &mut Vec<Problem>) -> Result<(), String> {
    let result: Value = serde_json::from_str(&repo::check_json()?).map_err(|e| e.to_string())?;
    if result["ok"].as_bool() == Some(true) {
        return Ok(());
    }
    for line in result["output"].as_str().unwrap_or("").lines() {
        let line = line.trim_start_matches("whystack: ");
        let (path, message) = match line.split_once(": ") {
            Some((path, message)) if !path.contains(' ') => {
                (repo::page_path(path), message.to_string())
            }
            _ => (String::new(), line.to_string()),
        };
        out.push(Problem {
            path,
            line: 0,
            message,
            source: "check",
        });
    }
    Ok(())
}

pub fn lint_json(reference: &str) -> Result<String, String> {
    let files = repo::read_files(reference, &[], lintable)?;
    let texts: HashMap<&str, &str> = files
        .iter()
        .filter_map(|(path, text)| text.as_deref().map(|t| (path.as_str(), t)))
        .collect();
    let mut problems = Vec::new();
    for (path, text) in &files {
        let Some(text) = text else { continue };
        if let Some((line, message)) = parse_problem(path, text) {
            problems.push(Problem {
                path: path.clone(),
                line,
                message,
                source: "lint",
            });
        }
        let in_skill = (path.starts_with("roles/") || path.starts_with("tools/"))
            && path.ends_with("/SKILL.md");
        if in_skill && reference != WORKTREE {
            skill_problems(path, text, &texts, &mut problems);
        }
    }
    if reference == WORKTREE {
        check_problems(&mut problems)?;
    }
    problems.sort_by(|a, b| a.path.cmp(&b.path).then(a.line.cmp(&b.line)));
    let list: Vec<Value> = problems
        .iter()
        .map(
            |p| json!({ "path": p.path, "line": p.line, "message": p.message, "source": p.source }),
        )
        .collect();
    Ok(json!({ "ref": reference, "checked": files.len(), "problems": list }).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_line_of_parse_errors() {
        assert_eq!(
            parse_problem("a.json", "{\n\"a\": 1,\n}").map(|p| p.0),
            Some(3)
        );
        assert_eq!(
            parse_problem("a.toml", "a = 1\nb = \n").map(|p| p.0),
            Some(2)
        );
        assert_eq!(
            parse_problem("a.yaml", "a: 1\nb: [\n").map(|p| p.0),
            Some(3)
        );
        assert!(parse_problem("a.json", "{}").is_none());
        assert!(parse_problem("a.toml", "a = 1").is_none());
        assert!(parse_problem("a.yaml", "a: 1").is_none());
    }

    #[test]
    fn checks_a_skill() {
        let files = HashMap::new();
        let mut out = Vec::new();
        let text = "---\nname: other\ndescription: Does a thing.\n---\n# x\n";
        skill_problems("roles/core/skills/demo/SKILL.md", text, &files, &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].line, 2);
        out.clear();
        skill_problems(
            "roles/core/skills/demo/SKILL.md",
            "# no front matter\n",
            &files,
            &mut out,
        );
        assert_eq!(out.len(), 1);
    }
}
