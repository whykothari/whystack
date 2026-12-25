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

pub const VSCODE: Agent = Agent {
    id: "vscode",
    project_files: &[".vscode/mcp.json"],
    company: "Microsoft",
    name: "VS Code",
    bins: &["code"],
    apps: &["Visual Studio Code.app"],
    config: ".vscode",
    mcp: false,
    acp: "",
    install: Install::None,
    site: "https://code.visualstudio.com",
    login: &[],
    logout: &[],
};

pub const OPENCODE: Agent = Agent {
    id: "opencode",
    project_files: &["opencode.json"],
    company: "OpenCode",
    name: "OpenCode",
    bins: &["opencode"],
    apps: &[],
    config: ".config/opencode",
    mcp: false,
    acp: "opencode",
    install: Install::Script("https://opencode.ai/install"),
    site: "https://opencode.ai",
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
