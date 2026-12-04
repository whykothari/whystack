use super::table::{Agent, Install};
use crate::engine::port::ModeWriter;
use crate::providers::port::AgentActs;

pub const GROK_BOT: Agent = Agent {
    id: "grok-bot",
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

impl ModeWriter for Standard {
    fn id(&self) -> &'static str {
        "standard"
    }
}
