use std::path::{Path, PathBuf};
use super::agent_table::{Agent, Install};
use crate::agents::agent_port::AgentActs;

pub const AGENT: Agent = Agent {
    id: "cursor",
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

pub fn cursor_data(home: &Path) -> PathBuf {
    std::env::var_os("CURSOR_DATA_DIR").map_or_else(|| home.join(AGENT.config), PathBuf::from)
}
