use super::agent_table::{Agent, Install};
use crate::agents::agent_port::{AgentActs, HomeSetup};

pub const AGENT: Agent = Agent {
    id: "antigravity",
    project_files: &[".agents/mcp_config.json"],
    company: "Google",
    name: "Antigravity",
    bins: &["agy", "antigravity"],
    apps: &["Antigravity.app"],
    config: ".gemini/antigravity",
    mcp: false,
    acp: "antigravity-acp",
    install: Install::None,
    site: "https://antigravity.google",
    login: &[],
    logout: &[],
};

pub struct Antigravity;

impl AgentActs for Antigravity {
    fn home_setup(&self) -> HomeSetup {
        HomeSetup {
            skills: Some(&[".gemini/config/skills", ".gemini/skills", ".gemini/antigravity-cli/skills"]),
            instructions: &[
                ".gemini/AGENTS.md",
                ".gemini/GEMINI.md",
                ".gemini/config/AGENTS.md",
                ".gemini/config/GEMINI.md",
            ],
            configs: &[
                ("settings", ".gemini/antigravity-cli/settings.json"),
                ("mcp", ".gemini/config/mcp_config.json"),
            ],
            ..HomeSetup::default()
        }
    }
}
