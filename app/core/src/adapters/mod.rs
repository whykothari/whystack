pub mod antigravity;
pub mod claude;
pub mod codex;
pub mod copilot;
pub mod cursor;
pub mod grok;
pub mod mcp_file;
pub mod standard;
pub mod table;

pub use table::{Agent, Install};

use crate::engine::port::ModeWriter;
use crate::providers::port::AgentActs;

pub const AGENTS: [Agent; 10] = [
    claude::AGENT,
    codex::AGENT,
    antigravity::AGENT,
    grok::AGENT,
    standard::GROK_BOT,
    cursor::AGENT,
    standard::VSCODE,
    copilot::AGENT,
    standard::OPENCODE,
    standard::MUSE,
];

pub const WRITERS: &[&dyn ModeWriter] = &[
    &claude::Claude,
    &copilot::Copilot,
    &cursor::Cursor,
    &antigravity::Antigravity,
    &codex::Codex,
    &standard::Standard,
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
        _ => &standard::Standard,
    }
}
