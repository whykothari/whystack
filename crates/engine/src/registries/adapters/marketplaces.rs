use whystack_stack::plugins::{CLAUDE_MARKETPLACE, CODEX_MARKETPLACE};

pub const MARKETPLACES: [&str; 2] = [CLAUDE_MARKETPLACE, CODEX_MARKETPLACE];
pub const MANIFESTS: [&str; 3] = ["plugin.json", ".claude-plugin/plugin.json", ".codex-plugin/plugin.json"];
