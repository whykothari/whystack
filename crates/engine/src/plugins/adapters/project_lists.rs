use super::*;
use whystack_providers::agents::connected_agents::name_of;
use whystack_providers::plugins::{
    opencode_path, permission, pi_excludes, plain_json, skill_config, skill_path, trusts_project,
};
use whystack_stack::find_stack::short;

pub struct Skill<'a> {
    pub name: &'a str,
    pub path: &'a Path,
}

pub fn skill_file(agent: &str, dir: &Path) -> Option<PathBuf> {
    Some(match agent {
        "copilot" | "vscode" => dir.join(".github/copilot/settings.local.json"),
        "antigravity" => dir.join(".agents/skills.json"),
        "opencode" => opencode_path(dir),
        "pi" => dir.join(".pi/settings.json"),
        _ => return None,
    })
}

fn switch_name(file: &Path, text: &str, key: &str, name: &str, on: bool) -> Result<String, String> {
    if on {
        return edit_lists::drop(file, text, &[key], |v| v.as_str().is_some_and(|s| s.eq_ignore_ascii_case(name)));
    }
    edit_lists::add(file, text, &[key], json!(name))
}

fn switch_rule(home: &Path, file: &Path, text: &str, name: &str, on: bool) -> Result<String, String> {
    let rule = |on: bool| json!({"action":"skill","resource":name,"effect":if on { "allow" } else { "deny" }});
    let new = edit_lists::drop(file, text, &["permissions"], |v| *v == rule(!on))?;
    let doc: Value = serde_json::from_str(&plain_json(&new)?).map_err(|e| e.to_string())?;
    let home = skill_config("opencode", home, false);
    let now = permission(&doc["permissions"], name).or_else(|| permission(&home["permissions"], name));
    if now.unwrap_or(true) == on {
        return Ok(new);
    }
    let new = edit_lists::drop(file, &new, &["permissions"], |v| *v == rule(on))?;
    edit_lists::add(file, &new, &["permissions"], rule(on))
}

fn switch_path(home: &Path, dir: &Path, file: &Path, text: &str, skill: &Skill, on: bool) -> Result<String, String> {
    if on {
        let base = dir.join(".pi");
        return edit_lists::drop(file, text, &["skills"], |v| {
            v.as_str().is_some_and(|s| s.starts_with('-') && pi_excludes(home, &base, s, skill.path))
        });
    }
    let shown = match (skill.path.strip_prefix(dir), skill.path.strip_prefix(home)) {
        (Ok(rest), _) => format!("../{}", rest.display()),
        (_, Ok(rest)) => format!("~/{}", rest.display()),
        _ => skill.path.display().to_string(),
    };
    edit_lists::add(file, text, &["skills"], json!(format!("-{shown}")))
}

pub fn switch_skill(
    agent: &str,
    (home, dir): (&Path, &Path),
    text: &str,
    skill: &Skill,
    on: bool,
) -> Result<String, String> {
    let file = skill_file(agent, dir).ok_or("this agent has no project setting for skills")?;
    match agent {
        "antigravity" => switch_name(&file, text, "exclude", skill.name, on),
        "opencode" => switch_rule(home, &file, text, skill.name, on),
        "pi" => switch_path(home, dir, &file, text, skill, on),
        _ => switch_name(&file, text, "disabledSkills", skill.name, on),
    }
}

pub fn set_skills(agent: &str, home: &Path, dir: &Path, names: &[&str], on: bool) -> Result<(), String> {
    let file = skill_file(agent, dir).ok_or("this agent has no project setting for skills")?;
    if !trusts_project(agent, home, dir) {
        let name = name_of(agent);
        return Err(format!(
            "{name} does not trust this project, so it skips {}. Trust it in {name} first",
            short(&file)
        ));
    }
    let find = |name: &str| {
        skill_path(agent, home, dir, name).ok_or_else(|| format!("{} does not load {name} here", name_of(agent)))
    };
    let found = names.iter().map(|name| Ok((*name, find(name)?.0))).collect::<Result<Vec<_>, String>>()?;
    let note = format!("turned {} {} in {}", if on { "on" } else { "off" }, names.join(", "), name_of(agent));
    edit_lists::save(Some(dir), &file, &note, |text| {
        found.iter().try_fold(text.to_string(), |text, (name, path)| {
            switch_skill(agent, (home, dir), &text, &Skill { name, path }, on)
        })
    })?;
    match names.iter().find(|name| find(name).is_ok_and(|(_, now)| now != on)) {
        Some(name) => Err(format!(
            "{name} is still {} in {}, because another settings file sets it",
            if on { "off" } else { "on" },
            name_of(agent)
        )),
        None => Ok(()),
    }
}
