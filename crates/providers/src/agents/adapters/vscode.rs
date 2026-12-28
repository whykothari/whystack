use super::agent_table::{Agent, Install};
use crate::agents::agent_port::{AgentActs, HomeSetup};

pub const AGENT: Agent = Agent {
    id: "vscode",
    project_files: &[".vscode/mcp.json"],
    company: "Microsoft",
    name: "VS Code",
    bins: &["code"],
    apps: &["Visual Studio Code.app"],
    config: ".vscode",
    mcp: false,
    acp: "",
    install: Install::Cask("visual-studio-code"),
    site: "https://code.visualstudio.com",
    login: &[],
    logout: &[],
};

pub struct VsCode;

impl AgentActs for VsCode {
    fn home_setup(&self) -> HomeSetup {
        HomeSetup {
            skills: Some(&[".copilot/skills", ".agents/skills"]),
            instructions: &[".copilot/copilot-instructions.md"],
            stack_rules: Some(".copilot/copilot-instructions.md"),
            configs: &[("mcp", "Library/Application Support/Code/User/mcp.json")],
            ..HomeSetup::default()
        }
    }
}
