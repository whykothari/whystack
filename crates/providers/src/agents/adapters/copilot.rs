use super::agent_table::{Agent, Install};
use crate::agents::agent_port::{AgentActs, HomeSetup};

pub const AGENT: Agent = Agent {
    id: "copilot",
    project_files: &[".mcp.json"],
    company: "Microsoft",
    name: "GitHub Copilot CLI",
    bins: &["copilot"],
    apps: &[],
    config: ".copilot",
    mcp: false,
    acp: "github-copilot-cli",
    install: Install::Npm("@github/copilot"),
    site: "https://github.com/features/copilot/cli",
    login: &["login"],
    logout: &[],
};

pub struct Copilot;

impl AgentActs for Copilot {
    fn home_setup(&self) -> HomeSetup {
        HomeSetup {
            skills: Some(&[".copilot/skills", ".agents/skills"]),
            instructions: &[".copilot/copilot-instructions.md"],
            stack_rules: Some(".copilot/copilot-instructions.md"),
            configs: &[("settings", ".copilot/settings.json"), ("mcp", ".copilot/mcp-config.json")],
            extras: &[".copilot/agents", ".copilot/hooks"],
        }
    }
}
