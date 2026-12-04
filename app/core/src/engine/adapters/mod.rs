pub mod antigravity;
pub mod claude;
pub mod codex;
pub mod copilot;
pub mod cursor;
pub mod mcp_file;
pub mod standard;

use crate::engine::port::ModeWriter;

pub const WRITERS: &[&dyn ModeWriter] = &[
    &claude::Claude,
    &copilot::Copilot,
    &cursor::Cursor,
    &antigravity::Antigravity,
    &codex::Codex,
    &standard::Standard,
];
