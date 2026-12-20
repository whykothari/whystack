use super::agent_table::{Agent, Install};
use crate::agents::agent_port::AgentActs;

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

impl AgentActs for Antigravity {}
