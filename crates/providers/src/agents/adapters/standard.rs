use super::agent_table::{Agent, Install};
use crate::agents::agent_port::AgentActs;

pub const GROK_BOT: Agent = Agent {
    id: "grok-bot",
    project_files: &[],
    company: "xAI",
    name: "Grok Bot",
    bins: &[],
    apps: &["Grok Bot.app"],
    config: "",
    mcp: false,
    acp: "",
    install: Install::None,
    site: "https://x.ai/bot",
    login: &[],
    logout: &[],
};

pub const MUSE: Agent = Agent {
    id: "muse",
    project_files: &[".mcp.json"],
    company: "Meta",
    name: "Muse Code",
    bins: &["muse"],
    apps: &[],
    config: "",
    mcp: false,
    acp: "muse-code",
    install: Install::None,
    site: "https://dev.meta.ai/docs/muse-code",
    login: &["login"],
    logout: &[],
};

pub struct Standard;

impl AgentActs for Standard {}
