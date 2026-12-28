use crate::new_stack::from_mac::{Built, Left, Want, secrets::holds_secret};
use std::fs;
use whystack_providers::agents::acts;
use whystack_stack::find_stack::short;

const SHARED: (&str, &str) = (".agents/AGENTS.md", "agents/AGENTS.md");
const CLAUDE: (&str, &str) = (".claude/CLAUDE.md", "agents/claude/CLAUDE.md");

fn reads_beside(text: &str) -> bool {
    text.split_whitespace()
        .any(|w| w.strip_prefix('@').is_some_and(|p| !p.starts_with(['~', '/']) && p.ends_with(".md")))
}

pub fn add(built: &mut Built, want: &Want) -> Result<(), String> {
    let mut places = vec![SHARED];
    if want.agents.iter().any(|a| a == "claude") {
        places.push(CLAUDE);
    }
    for file in want.agents.iter().filter_map(|a| acts(a).home_setup().stack_rules) {
        if !places.iter().any(|(f, _)| *f == file) {
            places.push((file, SHARED.1));
        }
    }
    let mut texts = [(SHARED.1, Vec::new()), (CLAUDE.1, Vec::new())];
    for (file, target) in places {
        let path = want.home.join(file);
        if fs::symlink_metadata(&path).is_err() {
            built.row(&path, "add", target);
            continue;
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let text = fs::read_to_string(&path);
        let why = match &text {
            Err(_) => Some("cannot be read"),
            Ok(text) if holds_secret(text) => Some("holds a secret"),
            Ok(text) if reads_beside(text) => Some("reads files next to it"),
            Ok(_) => None,
        };
        if let Some(why) = why {
            built.left.push(Left::new(&name, "rules", &format!("{} {why}.", short(&path))));
            continue;
        }
        built.rules.push(path.clone());
        built.row(&path, "move", target);
        let text = text.unwrap_or_default().trim_end().to_string();
        for (_, list) in texts.iter_mut().filter(|(t, _)| *t == target) {
            if !text.is_empty() && !list.contains(&text) {
                list.push(text.clone());
            }
        }
    }
    for (target, list) in texts.into_iter().filter(|(_, list)| !list.is_empty()) {
        let text = list.join("\n\n") + "\n";
        fs::write(built.stack.join(target), text).map_err(|e| format!("cannot write {target}: {e}"))?;
        built.shown.push(target.to_string());
    }
    Ok(())
}
