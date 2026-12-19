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
hooks.json
/starter.toml
/roles/*/*/*.toml
/roles/*/*/plugin.json
/output-styles/*.md
/mods/*/.claude-plugin/plugin.json
SKILL.md
";

pub const SKILL_HOMES: [&str; 25] = [
    "skills",
    "skills/.curated",
    "skills/.experimental",
    "skills/.system",
    ".aider-desk/skills",
    ".agents/skills",
    "data/skills",
    ".bob/skills",
    ".claude/skills",
    ".codeartsdoer/skills",
    ".codebuddy/skills",
    ".codemaker/skills",
    ".continue/skills",
    "agent/skills",
    ".forge/skills",
    ".inferencesh/skills",
    ".jazz/skills",
    ".kode/skills",
    ".lingma/skills",
    ".moxby/skills",
    ".terramind/skills",
    ".tinycloud/skills",
    ".trae/skills",
    ".neovate/skills",
    ".adal/skills",
];
