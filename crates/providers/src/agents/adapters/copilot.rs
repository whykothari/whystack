use super::agent_table::{Agent, Install};
use crate::agents::agent_port::AgentActs;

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
    login: &[],
    logout: &[],
};

pub struct Copilot;

impl AgentActs for Copilot {}
