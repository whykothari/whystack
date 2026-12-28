use super::agent_table::{Agent, Install};
use crate::agents::agent_port::{AgentActs, HomeSetup};

pub const AGENT: Agent = Agent {
    id: "pi",
    project_files: &[".pi/settings.json", ".pi/mcp.json"],
    company: "Earendil",
    name: "Pi",
    bins: &["pi"],
    apps: &[],
    config: ".pi",
    mcp: false,
    acp: "pi-acp",
    install: Install::Npm("@earendil-works/pi-coding-agent"),
    site: "https://pi.dev",
    login: &[],
    logout: &[],
};

pub struct Pi;

impl AgentActs for Pi {
    fn home_setup(&self) -> HomeSetup {
        HomeSetup {
            skills: Some(&[".pi/agent/skills", ".agents/skills"]),
            instructions: &[".pi/agent/AGENTS.override.md", ".pi/agent/AGENTS.md"],
            stack_rules: Some(".pi/agent/AGENTS.md"),
            configs: &[("settings", ".pi/agent/settings.json"), ("mcp", ".pi/agent/mcp.json")],
            extras: &[".pi/agent/extensions", ".pi/agent/prompts"],
        }
    }
}
