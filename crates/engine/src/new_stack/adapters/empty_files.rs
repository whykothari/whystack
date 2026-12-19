pub const EMPTY: [(&str, &str); 10] = [
    ("whystack.lock", ""),
    (".agents/plugins/marketplace.json", include_str!("../files/codex.json")),
    (".claude-plugin/marketplace.json", include_str!("../files/claude.json")),
    (".gitignore", include_str!("../files/gitignore")),
    ("README.md", include_str!("../files/README.md")),
    ("agents/AGENTS.md", include_str!("../files/AGENTS.md")),
    ("agents/claude/CLAUDE.md", include_str!("../files/CLAUDE.md")),
    ("agents/stack.toml", include_str!("../files/stack.toml")),
    ("roles/core/core/core.toml", include_str!("../files/core.toml")),
    ("roles/core/core/plugin.json", include_str!("../files/plugin.json")),
];
