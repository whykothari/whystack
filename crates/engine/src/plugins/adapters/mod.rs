pub mod claude;
pub mod codex;
pub mod copy_folder;
pub mod other_cli;

use super::*;
use whystack_providers::plugins::{Agent, Market};

pub struct Register<'a> {
    pub market: &'a str,
    pub repo: &'a Path,
    pub names: &'a [String],
    pub changed: &'a [String],
}

pub trait PluginAdapter: Sync {
    fn id(&self) -> &'static str;

    fn read(&self, home: &Path, m: &Market, repo: &Path) -> Agent;

    fn add(&self, home: &Path, id: &str) -> Result<(), String>;

    fn remove(&self, home: &Path, id: &str) -> Result<(), String>;

    fn set_every(&self, home: &Path, id: &str, on: bool) -> Result<(), String>;

    fn project_file(&self, dir: &Path) -> PathBuf {
        dir.to_path_buf()
    }

    fn set_project(&self, _home: &Path, _dir: &Path, _id: &str, _on: Option<bool>) -> Result<(), String> {
        Err(format!("{} has no per-project plugins", whystack_providers::agents::connected_agents::name_of(self.id())))
    }

    fn set_skills(&self, _dir: &Path, _names: &[&str], _on: bool) -> Result<(), String> {
        Err(format!(
            "{} cannot turn off one skill in one project",
            whystack_providers::agents::connected_agents::name_of(self.id())
        ))
    }

    fn has_trust(&self) -> bool {
        false
    }

    fn trust(&self, _home: &Path, _dir: &Path) -> Result<(), String> {
        Ok(())
    }

    fn register<X: Default>(&self, _ctx: &mut Ctx<X>, _job: &Register) -> Result<bool, String>
    where
        Self: Sized,
    {
        Ok(true)
    }
}

fn tool_of(id: &str) -> &str {
    id.split('@').next().unwrap_or(id)
}

pub type Registrar<X> = fn(&mut Ctx<X>, &Register) -> Result<bool, String>;

pub fn registrars<X: Default>() -> [(&'static str, Registrar<X>); 2] {
    [
        (claude::Claude.id(), |c, j| claude::Claude.register(c, j)),
        (codex::Codex.id(), |c, j| codex::Codex.register(c, j)),
    ]
}

static ALL: [&dyn PluginAdapter; 6] = [
    &claude::Claude,
    &codex::Codex,
    &copy_folder::CURSOR,
    &copy_folder::GROK,
    &other_cli::ANTIGRAVITY,
    &other_cli::COPILOT,
];

pub fn find(id: &str) -> Option<&'static dyn PluginAdapter> {
    ALL.iter().copied().find(|a| a.id() == id)
}
