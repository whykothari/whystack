use super::agent_table::{Agent, Install};
use crate::agents::agent_port::AgentActs;

pub const AGENT: Agent = Agent {
    id: "cursor",
    project_files: &[".cursor/mcp.json"],
    company: "xAI",
    name: "Cursor",
    bins: &["cursor-agent", "cursor"],
    apps: &["Cursor.app"],
    config: ".cursor",
    mcp: false,
    acp: "cursor",
    install: Install::Script("https://cursor.com/install"),
    site: "https://cursor.com/cli",
    login: &[],
    logout: &[],
};

pub struct Cursor;

impl AgentActs for Cursor {}
