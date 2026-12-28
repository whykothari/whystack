use super::agent_table::{Agent, Install};
use crate::agents::agent_port::{AgentActs, HomeSetup, signed};
use crate::agents::run_capped_all;
use serde_json::{Value, json};
use std::path::Path;
use std::time::Duration;
use whystack_base::run_program::Spec;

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
    install: Install::Cask("cursor-cli"),
    site: "https://cursor.com/cli",
    login: &["login"],
    logout: &["logout"],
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

    fn auth(&self, bin: &Path) -> Value {
        if !bin.ends_with("cursor-agent") {
            return json!({ "state": "unknown" });
        }
        let state = match run_capped_all(Spec::new(bin).arg("status"), Duration::from_secs(10)) {
            Ok((_, text)) if text.contains("Not logged in") => Some(false),
            Ok((true, text)) if text.contains("Logged in") => Some(true),
            _ => None,
        };
        signed(state, json!("Cursor account"))
    }
}
