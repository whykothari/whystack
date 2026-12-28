use super::agent_table::{Agent, Install};
use crate::agents::agent_port::{AgentActs, HomeSetup, signed};
use crate::agents::run_capped_all;
use serde_json::{Value, json};
use std::path::Path;
use std::time::Duration;
use whystack_base::run_program::Spec;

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
    install: Install::Cask("antigravity-cli"),
    site: "https://antigravity.google",
    login: &["login"],
    logout: &["logout"],
};

pub struct Antigravity;

impl AgentActs for Antigravity {
    fn home_setup(&self) -> HomeSetup {
        HomeSetup {
            skills: Some(&[".gemini/config/skills", ".gemini/skills", ".gemini/antigravity-cli/skills"]),
            instructions: &[
                ".gemini/AGENTS.md",
                ".gemini/GEMINI.md",
                ".gemini/config/AGENTS.md",
                ".gemini/config/GEMINI.md",
            ],
            stack_rules: Some(".gemini/AGENTS.md"),
            configs: &[
                ("settings", ".gemini/antigravity-cli/settings.json"),
                ("mcp", ".gemini/config/mcp_config.json"),
                ("hooks", ".gemini/config/hooks.json"),
            ],
            ..HomeSetup::default()
        }
    }

    fn auth(&self, bin: &Path) -> Value {
        let state = match run_capped_all(Spec::new(bin).args(["login", "--status"]), Duration::from_secs(10)) {
            Ok((true, _)) => Some(true),
            Ok((false, text)) if text.contains("not signed in") => Some(false),
            _ => None,
        };
        signed(state, json!("Google account"))
    }
}
