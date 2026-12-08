pub mod claude;
pub mod codex;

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

    fn project_file(&self, dir: &Path) -> PathBuf;

    fn set_project(&self, home: &Path, dir: &Path, id: &str, on: Option<bool>) -> Result<(), String>;

    fn has_trust(&self) -> bool {
        false
    }

    fn trust(&self, _home: &Path, _dir: &Path) -> Result<(), String> {
        Ok(())
    }

    fn register<X: Default>(&self, ctx: &mut Ctx<X>, job: &Register) -> Result<bool, String>
    where
        Self: Sized;
}

pub type Registrar<X> = fn(&mut Ctx<X>, &Register) -> Result<bool, String>;

pub fn registrars<X: Default>() -> [(&'static str, Registrar<X>); 2] {
    [
        (claude::Claude.id(), |c, j| claude::Claude.register(c, j)),
        (codex::Codex.id(), |c, j| codex::Codex.register(c, j)),
    ]
}

static ALL: [&dyn PluginAdapter; 2] = [&claude::Claude, &codex::Codex];

pub fn find(id: &str) -> Option<&'static dyn PluginAdapter> {
    ALL.iter().copied().find(|a| a.id() == id)
}
