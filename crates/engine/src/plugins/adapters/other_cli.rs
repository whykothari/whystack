use super::*;
use whystack_providers::agents::connected_agents::name_of;
use whystack_providers::plugins::{market, read_agent, run};
use whystack_stack::find_stack::root;

pub struct OtherCli {
    id: &'static str,
    from_market: bool,
}

pub static ANTIGRAVITY: OtherCli = OtherCli { id: "antigravity", from_market: false };
pub static COPILOT: OtherCli = OtherCli { id: "copilot", from_market: true };

fn tool_of(id: &str) -> &str {
    id.split('@').next().unwrap_or(id)
}

impl PluginAdapter for OtherCli {
    fn id(&self) -> &'static str {
        self.id
    }

    fn read(&self, home: &Path, m: &Market, repo: &Path) -> Agent {
        read_agent(self.id, home, m, repo)
    }

    fn add(&self, home: &Path, id: &str) -> Result<(), String> {
        let m = market()?;
        if self.from_market {
            let repo = root()?;
            let _ = run(self.id, home, &["plugin", "marketplace", "add", &repo.to_string_lossy()]);
            return run(self.id, home, &["plugin", "install", id]);
        }
        let tool = tool_of(id);
        let source = m.dirs.get(tool).ok_or_else(|| format!("the marketplace has no folder for {tool}"))?;
        run(self.id, home, &["plugin", "install", &source.to_string_lossy()])
    }

    fn remove(&self, home: &Path, id: &str) -> Result<(), String> {
        run(self.id, home, &["plugin", "uninstall", tool_of(id)])
    }

    fn set_every(&self, home: &Path, id: &str, on: bool) -> Result<(), String> {
        if !on {
            return Err(format!("{} has no per-project plugins", name_of(self.id)));
        }
        run(self.id, home, &["plugin", "enable", tool_of(id)])
    }

    fn has_project(&self) -> bool {
        false
    }
}
