pub mod agent_table;
pub mod antigravity;
pub mod chat_apps;
pub mod claude;
pub mod codex;
pub mod copilot;
pub mod cursor;
pub mod grok;
pub mod open_in;
pub mod opencode;
pub mod pi;
pub mod standard;
pub mod vscode;

pub use agent_table::{Agent, Install};

use crate::agents::agent_port::AgentActs;

pub const AGENTS: [Agent; 11] = [
    claude::AGENT,
    codex::AGENT,
    antigravity::AGENT,
    grok::AGENT,
    standard::GROK_BOT,
    cursor::AGENT,
    vscode::AGENT,
    copilot::AGENT,
    opencode::AGENT,
    pi::AGENT,
    standard::MUSE,
];

pub fn agent(id: &str) -> Option<&'static Agent> {
    AGENTS.iter().find(|a| a.id == id)
}

pub fn acts(id: &str) -> &'static dyn AgentActs {
    match id {
        "claude" => &claude::Claude,
        "codex" => &codex::Codex,
        "cursor" => &cursor::Cursor,
        "copilot" => &copilot::Copilot,
        "antigravity" => &antigravity::Antigravity,
        "grok" => &grok::Grok,
        "opencode" => &opencode::OpenCode,
        "pi" => &pi::Pi,
        "vscode" => &vscode::VsCode,
        _ => &standard::Standard,
    }
}
