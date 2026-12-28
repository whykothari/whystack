use super::agent_table::{Agent, Install};
use crate::agents::agent_port::{AgentActs, HomeSetup, signed};
use crate::agents::run_capped_all;
use serde_json::{Value, json};
use std::path::Path;
use std::time::Duration;
use whystack_base::run_program::Spec;

pub const AGENT: Agent = Agent {
    id: "grok",
    project_files: &[".grok/config.toml"],
    company: "xAI",
    name: "Grok Build",
    bins: &["grok"],
    apps: &[],
    config: ".grok",
    mcp: false,
    acp: "grok-build",
    install: Install::Npm("@xai-official/grok"),
    site: "https://x.ai/cli",
    login: &["login", "--oauth"],
    logout: &["logout"],
};

pub struct Grok;

fn state(bin: &Path, limit: Duration) -> Option<bool> {
    match run_capped_all(Spec::new(bin).arg("models"), limit) {
        Ok((true, text)) => signed_in(&text),
        _ => None,
    }
}

pub fn signed_in(text: &str) -> Option<bool> {
    let text = text.to_lowercase();
    if text.contains("you are logged in") {
        Some(true)
    } else if text.contains("not authenticated") || text.contains("not logged in") {
        Some(false)
    } else {
        None
    }
}

impl AgentActs for Grok {
    fn home_setup(&self) -> HomeSetup {
        HomeSetup {
            skills: Some(&[".grok/skills", ".agents/skills"]),
            instructions: &[".grok/AGENTS.md"],
            stack_rules: Some(".grok/AGENTS.md"),
            configs: &[("settings", ".grok/config.toml")],
            extras: &[".grok/rules", ".grok/hooks", ".grok/plugins"],
        }
    }

    fn checks_login(&self) -> bool {
        true
    }

    fn auth(&self, bin: &Path) -> Value {
        let limit = Duration::from_secs(10);
        let mut found = state(bin, limit);
        if found == Some(false) {
            found = state(bin, limit).or(found);
        }
        signed(found, json!("Grok account"))
    }
}
