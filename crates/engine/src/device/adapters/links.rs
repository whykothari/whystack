use super::*;
use whystack_providers::agents::{AGENTS, acts};
use whystack_stack::registry::STYLES;

pub const SCAN: &[&str] = &[".agents/skills", ".claude/skills", ".claude/output-styles", ".codex/skills"];
pub const EXTRA_SKILLS: &str = ".claude/skills";

pub fn destinations(stack: &Path, home: &Path) -> Vec<(PathBuf, PathBuf)> {
    let mut links = vec![
        (stack.join("agents/AGENTS.md"), home.join(".agents/AGENTS.md")),
        (stack.join(STYLES), home.join(".agents/styles")),
    ];
    for file in AGENTS.iter().filter_map(|a| acts(a.id).home_setup().stack_rules) {
        let pair = (stack.join("agents/AGENTS.md"), home.join(file));
        if !links.contains(&pair) {
            links.push(pair);
        }
    }
    for (src, dst) in [
        ("agents/claude/CLAUDE.md", ".claude/CLAUDE.md"),
        ("mods/statusline/statusline.sh", ".claude/statusline.sh"),
        ("hooks/privacy-guard/privacy-guard.py", ".claude/hooks/privacy-guard.py"),
    ] {
        links.push((stack.join(src), home.join(dst)));
    }
    let styles = stack.join(STYLES);
    for name in whystack_stack::stack_files::names_in(&styles).into_iter().filter(|n| n.ends_with(".md")) {
        links.push((styles.join(&name), home.join(".claude/output-styles").join(name)));
    }
    links
}

pub fn off(home: &Path, agents: &Agents) -> Vec<PathBuf> {
    let mut off: Vec<_> = all()
        .iter()
        .filter(|a| !agents.on(a.id()))
        .filter_map(|a| a.settings(home).parent().map(Path::to_path_buf))
        .collect();
    let mut rules: BTreeMap<_, bool> = BTreeMap::new();
    for agent in AGENTS {
        if let Some(file) = acts(agent.id).home_setup().stack_rules {
            *rules.entry(file).or_default() |= agents.on(agent.id);
        }
    }
    off.extend(rules.into_iter().filter(|(_, on)| !on).map(|(file, _)| home.join(file)));
    off
}

pub fn privacy_notice(ctx: &mut Ctx, agents: &Agents) {
    if agents.on("claude")
        && ctx.env.repo().join("hooks/privacy-guard/privacy-guard.py").exists()
        && !ctx.env.home.join(".claude/hooks/private-terms.txt").is_file()
    {
        ctx.say("add your private terms to ~/.claude/hooks/private-terms.txt, one per line, so the privacy guard can find them");
    }
}
