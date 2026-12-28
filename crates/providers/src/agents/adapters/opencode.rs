use super::agent_table::{Agent, Install};
use crate::agents::agent_port::{AgentActs, HomeSetup};

pub const AGENT: Agent = Agent {
    id: "opencode",
    project_files: &["opencode.json", "opencode.jsonc"],
    company: "OpenCode",
    name: "OpenCode",
    bins: &["opencode"],
    apps: &[],
    config: ".config/opencode",
    mcp: false,
    acp: "opencode",
    install: Install::Formula("opencode"),
    site: "https://opencode.ai",
    login: &[],
    logout: &[],
};

pub struct OpenCode;

impl AgentActs for OpenCode {
    fn home_setup(&self) -> HomeSetup {
        HomeSetup {
            skills: Some(&[".config/opencode/skills", ".agents/skills", ".claude/skills"]),
            instructions: &[".config/opencode/AGENTS.md"],
            stack_rules: Some(".config/opencode/AGENTS.md"),
            configs: &[("settings", ".config/opencode/opencode.json"), ("settings", ".config/opencode/opencode.jsonc")],
            extras: &[".config/opencode/agents", ".config/opencode/commands", ".config/opencode/plugins"],
        }
    }
}
