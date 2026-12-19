use whystack_stack::plugins::{CLAUDE_MARKETPLACE, CODEX_MARKETPLACE};

pub const MARKETPLACES: [&str; 2] = [CLAUDE_MARKETPLACE, CODEX_MARKETPLACE];
pub const MANIFESTS: [&str; 3] = ["plugin.json", ".claude-plugin/plugin.json", ".codex-plugin/plugin.json"];

pub const OFFICIAL: [(&str, &str); 2] = [
    ("claude-plugins-official", "https://github.com/anthropics/claude-plugins-official"),
    ("openai-curated", "https://github.com/openai/plugins"),
];

pub const CATALOG: &str = "/.claude-plugin/marketplace.json
/.agents/plugins/marketplace.json
plugin.json
mcp.json
.mcp.json
/agents/stack.toml
/plugins/*/plugin.json
/hooks/*
/starter.toml
/roles/*/*/*.toml
/roles/*/*/plugin.json
/output-styles/*.md
/mods/*/.claude-plugin/plugin.json
/skills/*/SKILL.md
";
