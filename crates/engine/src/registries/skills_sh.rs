use super::{Kind, add_with, all, copy_entry, entries, git_copy};
use serde_json::{Value, json};
use std::fs;
use std::time::Duration;
use whystack_base::web_request::{get_text, query_part};
use whystack_stack::registry::git_address;
use whystack_stack::stack_files::{check_name, parse, text_of};
use whystack_stack::text_checks::md_links;

const SEARCH_URL: &str = "https://skills.sh/api/search";
const AUDIT_URL: &str = "https://www.skills.sh/tele/audit";
const MAX_BYTES: u64 = 1_000_000;
const MAX_TEXT: usize = 20_000;
const LIMIT: usize = 20;
const RISKS: [&str; 5] = ["safe", "low", "medium", "high", "critical"];
const FIRST_BLOCKED: usize = 3;

fn repo_url(source: &str) -> Result<String, String> {
    let bad = || format!("{source} is not owner/repo on GitHub");
    let (url, at) = git_address(source).map_err(|_| bad())?;
    if at.is_some() || source.contains(':') || !url.starts_with("https://github.com/") {
        return Err(bad());
    }
    Ok(url)
}

pub fn search_json(query: &str) -> Result<String, String> {
    let q = query.trim();
    if q.chars().count() < 2 || q.len() > 100 {
        return Ok(json!({ "skills": [] }).to_string());
    }
    let url = format!("{SEARCH_URL}?q={}&limit={LIMIT}", query_part(q));
    let body =
        get_text(&url, MAX_BYTES, Duration::from_secs(15)).map_err(|e| format!("cannot search skills.sh: {e}"))?;
    let value: Value = serde_json::from_str(&body).map_err(|e| format!("cannot read skills.sh: {e}"))?;
    let skills: Vec<Value> = value["skills"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| {
            let (source, skill) = (s["source"].as_str()?, s["skillId"].as_str()?);
            (repo_url(source).is_ok() && check_name(skill).is_ok())
                .then(|| json!({ "source": source, "skill": skill, "installs": s["installs"].as_u64().unwrap_or(0) }))
        })
        .collect();
    Ok(json!({ "skills": skills }).to_string())
}

fn audits(source: &str, skill: &str) -> Vec<(String, String)> {
    let url = format!("{AUDIT_URL}?source={}&skills={}", query_part(source), query_part(skill));
    let value: Value = get_text(&url, MAX_BYTES, Duration::from_secs(15))
        .ok()
        .and_then(|body| serde_json::from_str(&body).ok())
        .unwrap_or_default();
    value[skill]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(provider, v)| Some((provider.clone(), v["risk"].as_str()?.to_lowercase())))
        .collect()
}

fn blocked(list: &[(String, String)]) -> bool {
    list.iter().any(|(_, risk)| RISKS.iter().position(|r| r == risk).is_some_and(|at| at >= FIRST_BLOCKED))
}

fn gate(skill: &str, found: &[(String, String)], reviewed: bool) -> Result<(), String> {
    if blocked(found) {
        return Err(format!("a skills.sh audit marks {skill} as high risk, so whystack does not install it"));
    }
    if found.is_empty() && !reviewed {
        return Err(format!("skills.sh has no audit for {skill}. Read the source first"));
    }
    Ok(())
}

fn asked(body: &str) -> Result<(Value, String, String), String> {
    let value = parse(body)?;
    let source = text_of(&value, "source")?.to_string();
    let skill = text_of(&value, "skill")?.to_string();
    check_name(&skill)?;
    let url = repo_url(&source)?;
    Ok((value, skill, url))
}

fn outside_links(text: &str) -> Vec<String> {
    let escapes = |link: &str| {
        let mut depth = 0;
        link.starts_with('/')
            || link.split('/').any(|part| {
                depth += match part {
                    "" | "." => 0,
                    ".." => -1,
                    _ => 1,
                };
                depth < 0
            })
    };
    md_links(text).into_iter().filter(|link| escapes(link)).collect()
}

pub fn review_json(body: &str) -> Result<String, String> {
    let (value, skill, url) = asked(body)?;
    let found = audits(text_of(&value, "source")?, &skill);
    let staged = git_copy::stage(&url, None)?;
    let dir = staged.dir();
    let folder = entries(&dir)
        .into_iter()
        .find(|e| e.kind == Kind::Skill && e.name == skill)
        .and_then(|e| e.folder)
        .ok_or_else(|| format!("{url} has no skill named {skill} that whystack can read"))?;
    let full =
        fs::read_to_string(dir.join(&folder).join("SKILL.md")).map_err(|e| format!("cannot read SKILL.md: {e}"))?;
    let text: String = full.chars().take(MAX_TEXT).collect();
    let list: Vec<Value> = found.iter().map(|(provider, risk)| json!({ "provider": provider, "risk": risk })).collect();
    Ok(json!({
        "audits": list, "blocked": blocked(&found), "text": text, "commit": staged.commit, "outside": outside_links(&full),
        "page": copy_entry::page(&url, &folder, &staged.commit),
    })
    .to_string())
}

pub fn source_json(body: &str) -> Result<String, String> {
    let (value, skill, url) = asked(body)?;
    let source = text_of(&value, "source")?;
    gate(&skill, &audits(source, &skill), value["reviewed"] == json!(true))?;
    let shop = match all()?.into_iter().find(|r| r.url == url && r.git_ref.is_none()) {
        Some(shop) => {
            let has = |shop| {
                git_copy::copy_of(shop)
                    .is_some_and(|copy| entries(&copy).iter().any(|e| e.kind == Kind::Skill && e.name == skill))
            };
            if !has(&shop) {
                git_copy::fetch(&shop)?;
            }
            shop
        }
        None => add_with(source, None, None, Some(&source.replace('/', "-")))?,
    };
    Ok(json!({ "registry": shop.name }).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn audit(risks: &[&str]) -> Vec<(String, String)> {
        risks.iter().map(|r| ("scan".to_string(), r.to_string())).collect()
    }

    #[test]
    fn installs_only_audited_or_read_skills() {
        assert!(gate("a", &audit(&["safe", "low", "medium"]), false).is_ok());
        assert!(gate("a", &audit(&["safe", "high"]), true).is_err());
        assert!(gate("a", &audit(&["critical"]), true).is_err());
        assert!(gate("a", &[], false).is_err());
        assert!(gate("a", &[], true).is_ok());
    }

    #[test]
    fn finds_links_that_leave_the_skill() {
        let text = "[a](lanes/a.md) [b](../other/b.md) [c](https://x.dev) [d](lanes/../c.md) [e](/etc/e.md)";
        assert_eq!(outside_links(text), ["../other/b.md", "/etc/e.md"]);
    }

    #[test]
    fn takes_only_github_owner_repo() {
        assert_eq!(repo_url("anthropics/skills").unwrap(), "https://github.com/anthropics/skills");
        for bad in ["anthropics/skills@v1", "https://gitlab.com/a/b", "git@github.com:a/b", "a", "../a/b"] {
            assert!(repo_url(bad).is_err(), "{bad}");
        }
    }
}
