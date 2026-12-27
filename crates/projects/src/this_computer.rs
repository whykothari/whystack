use std::path::{Path, PathBuf};
use whystack_stack::registry::STYLES;

pub fn stack_links(stack: &Path, home: &Path) -> Vec<(PathBuf, PathBuf)> {
    let agents = home.join(".agents");
    let mut links = vec![
        (stack.join("agents/AGENTS.md"), agents.join("AGENTS.md")),
        (stack.join("agents/AGENTS.md"), home.join(".codex/AGENTS.md")),
        (stack.join("agents/claude/CLAUDE.md"), home.join(".claude/CLAUDE.md")),
        (stack.join(STYLES), agents.join("styles")),
        (stack.join("mods/statusline/statusline.sh"), home.join(".claude/statusline.sh")),
        (stack.join("hooks/privacy-guard/privacy-guard.py"), home.join(".claude/hooks/privacy-guard.py")),
    ];
    let styles = stack.join(STYLES);
    for name in whystack_stack::stack_files::names_in(&styles).into_iter().filter(|n| n.ends_with(".md")) {
        links.push((styles.join(&name), home.join(".claude/output-styles").join(name)));
    }
    links
}
