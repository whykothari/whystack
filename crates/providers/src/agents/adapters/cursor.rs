use super::agent_table::{Agent, Install};
use crate::agents::agent_port::{AgentActs, HomeSetup};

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

impl AgentActs for Cursor {
    fn home_setup(&self) -> HomeSetup {
        HomeSetup {
            skills: Some(&[".cursor/skills", ".agents/skills", ".claude/skills", ".codex/skills"]),
            configs: &[("mcp", ".cursor/mcp.json"), ("hooks", ".cursor/hooks.json")],
            extras: &[".cursor/agents", ".cursor/commands", ".cursor/rules", ".cursor/skills-cursor"],
            ..HomeSetup::default()
        }
    }
}
