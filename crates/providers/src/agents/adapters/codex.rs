use super::agent_table::{Agent, Install};
use crate::agents::agent_port::{AgentActs, HomeSetup};
use crate::agents::run_capped_all;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::Duration;
use whystack_base::run_program::Spec;

pub const AGENT: Agent = Agent {
    id: "codex",
    project_files: &[".codex/config.toml"],
    company: "OpenAI",
    name: "Codex",
    bins: &["codex"],
    apps: &["Codex.app", "ChatGPT.app"],
    config: ".codex",
    mcp: true,
    acp: "codex-acp",
    install: Install::Npm("@openai/codex"),
    site: "https://developers.openai.com/codex",
    login: &["login"],
    logout: &["logout"],
};

pub struct Codex;

impl AgentActs for Codex {
    fn home_setup(&self) -> HomeSetup {
        HomeSetup {
            skills: Some(&[".agents/skills", ".codex/skills", ".codex/skills/.system"]),
            instructions: &[".codex/AGENTS.override.md", ".codex/AGENTS.md"],
            stack_rules: Some(".codex/AGENTS.md"),
            configs: &[("settings", ".codex/config.toml"), ("hooks", ".codex/hooks.json")],
            extras: &[".codex/agents", ".codex/prompts", ".codex/rules", ".codex/keybindings.json"],
        }
    }

    fn checks_login(&self) -> bool {
        true
    }

    fn auth(&self, bin: &Path) -> Value {
        match run_capped_all(Spec::new(bin).args(["login", "status"]), Duration::from_secs(10)) {
            Ok((true, text)) => {
                let method = text
                    .lines()
                    .find_map(|l| l.strip_prefix("Logged in using "))
                    .and_then(|rest| rest.split(" - ").next());
                json!({ "state": "signed_in", "detail": method })
            }
            Ok((false, _)) => json!({ "state": "signed_out" }),
            Err(_) => json!({ "state": "unknown" }),
        }
    }
}

pub fn codex_config(home: &Path) -> PathBuf {
    home.join(AGENT.config).join("config.toml")
}
