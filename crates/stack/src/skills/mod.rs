mod add_from_url;
mod deleted_skills;
mod registry_skills;

pub use add_from_url::*;
pub use deleted_skills::*;
pub use registry_skills::*;

use crate::Stack;
use crate::check_all::Report;
use crate::registry::PLUGINS;
use crate::roles::add_to_list;
use crate::stack_files::{
    check_name, make_dir, names_in, no_links, parse, stack_lock, text_of, write_file, yaml_quote,
};
use crate::text_checks::frontmatter;
use serde_json::json;
use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

impl Stack {
    pub fn skills_in(&self, kind: &str, names: &[String]) -> Vec<PathBuf> {
        let mut out = Vec::new();
        for name in names {
            let dir = self.root.join(kind).join(name).join("skills");
            for skill in names_in(&dir) {
                let path = dir.join(&skill);
                if path.join("SKILL.md").is_file() {
                    out.push(path);
                }
            }
        }
        out
    }

    pub fn role_skills(&self, modes: &[String]) -> Vec<PathBuf> {
        let mut out = Vec::new();
        for mode in modes {
            if let Some(config) = self.config_of(mode) {
                out.extend(
                    crate::registry::mode_listed(&config, "skills")
                        .into_iter()
                        .map(|n| self.root.join(crate::registry::SKILLS).join(n))
                        .filter(|d| d.join("SKILL.md").is_file()),
                );
            }
        }
        out.extend(self.skills_in(PLUGINS, &self.role_tools(modes)));
        out
    }

    pub fn all_skills(&self) -> Vec<PathBuf> {
        let registry = self.root.join(crate::registry::SKILLS);
        let mut all: BTreeSet<PathBuf> = names_in(&registry)
            .into_iter()
            .map(|n| registry.join(n))
            .filter(|d| d.join("SKILL.md").is_file())
            .collect();
        all.extend(self.skills_in(PLUGINS, &self.tools()));
        all.into_iter().collect()
    }
}

pub fn new_skill_json(body: &str) -> Result<String, String> {
    let value = parse(body)?;
    let _lock = stack_lock()?;
    let owner = text_of(&value, "owner")?;
    let name = text_of(&value, "name")?;
    let description = text_of(&value, "description")?.trim();
    let call_only = value["call_only"].as_bool().unwrap_or(true);
    check_name(name)?;
    if description.is_empty() || description.contains('\n') {
        return Err("give a description of one line".to_string());
    }
    let folder = skill_folder(owner, name)?;
    let config = own_config(owner);
    if folder.exists() {
        let holder = if config.is_some() { format!("{}/", crate::registry::SKILLS) } else { owner.to_string() };
        return Err(format!("{holder} already has a skill named {name}"));
    }
    if let Some((path, full)) = &config
        && !full.is_file()
    {
        return Err(format!("{path} does not exist"));
    }
    let invoke = if call_only { "disable-model-invocation: true\n" } else { "" };
    let text = format!(
        "---\nname: {name}\ndescription: {}\n{invoke}---\n\n# {name}\n\nWrite the steps of the skill here.\n",
        yaml_quote(description)
    );
    make_dir(&folder)?;
    write_file(&folder.join("SKILL.md"), &text)?;
    if call_only {
        make_dir(&folder.join("agents"))?;
        write_file(&folder.join("agents/openai.yaml"), "policy:\n  allow_implicit_invocation: false\n")?;
    }
    let path = match config {
        Some((path, full)) => {
            add_to_list(&full, &path, "skills", name)?;
            format!("{}/{name}/SKILL.md", crate::registry::SKILLS)
        }
        None => format!("{owner}/skills/{name}/SKILL.md"),
    };
    Ok(json!({ "ok": true, "path": path }).to_string())
}

pub fn delete_skill_json(body: &str) -> Result<String, String> {
    let value = parse(body)?;
    let _lock = stack_lock()?;
    let owner = text_of(&value, "owner")?;
    let name = text_of(&value, "name")?;
    check_name(name)?;
    let folder = skill_folder(owner, name)?;
    no_links(&folder)?;
    if !folder.join("SKILL.md").is_file() {
        return Err(format!("{owner} has no skill named {name}"));
    }
    if drop_from_modes(owner, name)? {
        return Ok(json!({ "ok": true }).to_string());
    }
    put_skill(&folder, owner, name)?;
    Ok(json!({ "ok": true }).to_string())
}

pub(crate) fn check_skills(r: &mut Report) {
    let mut seen = BTreeSet::new();
    let skills: Vec<_> = r.stack.all_skills().into_iter().filter(|s| !r.shop_skill(s)).collect();
    for skill in skills {
        let file = skill.join("SKILL.md");
        let text = fs::read_to_string(&file).unwrap_or_default();
        let name = frontmatter(&text, "name");
        let desc = frontmatter(&text, "description");
        let folder = skill.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if name != folder {
            r.fail(&file, format!("name '{name}' must match the folder name"));
        }
        if desc.is_empty() {
            r.fail(&file, "description is missing");
        }
        if desc.chars().count() > 1024 {
            r.fail(&file, "description is longer than 1024 characters");
        }
        if text.lines().count() > 500 {
            r.fail(&file, "SKILL.md is longer than 500 lines; move detail to references/");
        }
        if !seen.insert(name.clone()) {
            r.fail(&file, format!("another skill is named {name}"));
        }
        let claude = if frontmatter(&text, "disable-model-invocation") == "true" { "invoke-only" } else { "auto" };
        let yaml = fs::read_to_string(skill.join("agents/openai.yaml")).unwrap_or_default();
        let off = yaml.lines().any(|l| {
            l.trim_start_matches(' ')
                .strip_prefix("allow_implicit_invocation:")
                .is_some_and(|v| v.trim_start_matches(' ').starts_with("false"))
        });
        let codex = if off { "invoke-only" } else { "auto" };
        if claude != codex {
            r.fail(
                &file,
                format!(
                    "Claude loads it {claude}, Codex {codex}; set both disable-model-invocation and agents/openai.yaml"
                ),
            );
        }
    }
}
