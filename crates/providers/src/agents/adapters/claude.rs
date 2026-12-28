use super::agent_table::{Agent, Install};
use crate::agents::agent_port::{AgentActs, HomeSetup, signed};
use crate::agents::run_capped;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::Duration;
use whystack_base::run_program::Spec;

pub const AGENT: Agent = Agent {
    id: "claude",
    project_files: &[".claude/settings.local.json", ".mcp.json"],
    company: "Anthropic",
    name: "Claude Code",
    bins: &["claude"],
    apps: &["Claude.app"],
    config: ".claude",
    mcp: true,
    acp: "claude-acp",
    install: Install::Cask("claude-code"),
    site: "https://claude.com/product/claude-code",
    login: &["auth", "login"],
    logout: &["auth", "logout"],
};

pub struct Claude;

impl AgentActs for Claude {
    fn mcp_login_needs_terminal(&self) -> bool {
        true
    }

    fn home_setup(&self) -> HomeSetup {
        HomeSetup {
            skills: Some(&[".claude/skills"]),
            instructions: &[".claude/CLAUDE.md"],
            stack_rules: None,
            configs: &[("settings", ".claude/settings.json")],
            extras: &[
                ".claude/agents",
                ".claude/commands",
                ".claude/hooks",
                ".claude/output-styles",
                ".claude/rules",
                ".claude/keybindings.json",
                ".claude/statusline.sh",
            ],
        }
    }

    fn checks_login(&self) -> bool {
        true
    }

    fn auth(&self, bin: &Path) -> Value {
        let unknown = json!({ "state": "unknown" });
        let Ok((_, text)) = run_capped(Spec::new(bin).args(["auth", "status", "--json"]), Duration::from_secs(10))
        else {
            return unknown;
        };
        let Ok(status) = serde_json::from_str::<Value>(&text) else {
            return unknown;
        };
        signed(status["loggedIn"].as_bool(), status["authMethod"].clone())
    }
}

pub fn claude_settings(home: &Path) -> PathBuf {
    home.join(AGENT.config).join("settings.json")
}

pub fn claude_json(home: &Path) -> PathBuf {
    std::env::var_os("CLAUDE_CONFIG_DIR").map_or_else(|| home.to_path_buf(), PathBuf::from).join(".claude.json")
}
