use super::*;
use whystack_providers::plugins::{home_note, read_agent};

pub struct SkillsOnly(&'static str);

pub static OPENCODE: SkillsOnly = SkillsOnly("opencode");
pub static PI: SkillsOnly = SkillsOnly("pi");

impl SkillsOnly {
    fn refuse(&self) -> Result<(), String> {
        Err(home_note(self.0).unwrap_or_default().to_string())
    }
}

impl PluginAdapter for SkillsOnly {
    fn id(&self) -> &'static str {
        self.0
    }

    fn read(&self, home: &Path, m: &Market, repo: &Path) -> Agent {
        read_agent(self.0, home, m, repo)
    }

    fn add(&self, _home: &Path, _id: &str) -> Result<(), String> {
        self.refuse()
    }

    fn remove(&self, _home: &Path, _id: &str) -> Result<(), String> {
        self.refuse()
    }

    fn set_every(&self, _home: &Path, _id: &str, _on: bool) -> Result<(), String> {
        self.refuse()
    }

    fn set_project(&self, _home: &Path, _dir: &Path, _id: &str, _on: Option<bool>) -> Result<(), String> {
        self.refuse()
    }

    fn set_skills(&self, home: &Path, dir: &Path, names: &[&str], on: bool) -> Result<(), String> {
        project_lists::set_skills(self.0, home, dir, names, on)
    }
}
