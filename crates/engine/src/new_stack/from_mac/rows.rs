use super::{Built, Want, secrets::hide};
use crate::device::{adapters::all, link_stack::merged};
use crate::mode::mode_diff::{Seen, unified};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use whystack_base::{config_text, file_hash::sha256, json_paths};
use whystack_stack::{Stack, find_stack::short};

fn diff(path: &str, old: Option<&str>, new: &str) -> String {
    let seen = Seen { old_name: path.into(), new_name: path.into(), path: path.into(), text: None, context: 3 };
    unified(&seen, old, Some(new)).0
}

fn files_in(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() { files_in(&path, out) } else { out.push(path) }
    }
}

fn changed_parts(path: &Path, old: &Value, new: &Value) -> (String, String) {
    let (mut before, mut after) = (json!({}), json!({}));
    for op in json_paths::ops(old, new) {
        for (doc, from) in [(&mut before, old), (&mut after, new)] {
            if let Some(value) = json_paths::get(from, &op.path) {
                json_paths::set(doc, &op.path, value.clone());
            }
        }
    }
    let show = |doc: &Value| if *doc == json!({}) { String::new() } else { config_text::render(path, &hide("", doc)) };
    (show(&before), show(&after))
}

pub fn add(built: &mut Built, want: &Want) -> Result<(), String> {
    let mut all_text = String::new();
    let mut files = Vec::new();
    files_in(&built.stack, &mut files);
    for file in files {
        let bytes = fs::read(&file).map_err(|e| format!("cannot read {}: {e}", file.display()))?;
        let rel = file.strip_prefix(&built.stack).unwrap_or(&file);
        all_text.push_str(&format!("{} {}\n", rel.display(), sha256(&bytes)));
    }
    let stack = Stack::load(&built.stack)?;
    let mut homes: Vec<(PathBuf, Option<Value>)> = built.edits.keys().map(|p| (p.clone(), None)).collect();
    for agent in all().iter().filter(|a| want.agents.iter().any(|w| w == a.id())) {
        let file = agent.settings(&want.home);
        let prefs = json_paths::merge(&stack.stack_prefs(agent.id())?, &stack.stack_hooks(agent.id())?);
        let text = match built.edits.get(&file) {
            Some((_, new)) => new.clone(),
            None => fs::read_to_string(&file).unwrap_or_default(),
        };
        let have = if text.trim().is_empty() { json!({}) } else { config_text::read(&file, &text)? };
        homes.retain(|(p, _)| *p != file);
        homes.push((file, Some(merged(&have, &prefs, *agent))));
    }
    homes.sort_by(|a, b| a.0.cmp(&b.0));
    for (file, last) in homes {
        let edit = built.edits.get(&file);
        let old_text = edit.map_or_else(|| fs::read_to_string(&file).ok(), |(old, _)| old.clone());
        let read = |text: &str| if text.trim().is_empty() { Ok(json!({})) } else { config_text::read(&file, text) };
        let old = read(old_text.as_deref().unwrap_or_default())?;
        let new = match (last, edit) {
            (Some(value), _) => value,
            (None, Some((_, text))) => read(text)?,
            (None, None) => continue,
        };
        if old == new {
            continue;
        }
        let ops: Vec<String> =
            json_paths::ops(&old, &new).iter().map(|op| format!("{:?} {:?}", op.path, op.value)).collect();
        let (a, b) = changed_parts(&file, &old, &new);
        all_text.push_str(&format!("{} {}\n{a}\n", file.display(), ops.join("\n")));
        let path = short(&file);
        let change = if old_text.is_some() { "edit" } else { "add" };
        built
            .rows
            .push(json!({ "path": path, "change": change, "diff": diff(&path, old_text.is_some().then_some(&a), &b) }));
    }
    for rel in &built.shown {
        let text = fs::read_to_string(built.stack.join(rel)).map_err(|e| format!("cannot read {rel}: {e}"))?;
        let path = format!("~/.whystack/stack/{rel}");
        built.rows.push(json!({ "path": path, "change": "add", "diff": diff(&path, None, &text) }));
    }
    let moves = built.moves.iter().map(|m| format!("{} {}\n", m.from.display(), m.skill));
    all_text.extend(moves);
    all_text.extend(built.rules.iter().map(|r| format!("{}\n", r.display())));
    all_text.extend(built.left.iter().map(|l| format!("{} {} {}\n", l.kind, l.name, l.why)));
    built.sum = sha256(all_text.as_bytes());
    Ok(())
}
