use super::{Built, Left, Want, secrets::hide, skills::SHARED};
use crate::Agents;
use crate::device::adapters::{all, links};
use crate::device::{link_stack::merged, own_plugin};
use crate::mode::mode_diff::{Seen, unified};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use whystack_base::{config_text, file_hash::sha256, json_paths};
use whystack_providers::agents::bin_of;
use whystack_stack::find_stack::{clone_mcp, short, starter};
use whystack_stack::{Stack, registry::SKILLS};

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

fn new_links(built: &mut Built, want: &Want) {
    let mut places = links::destinations(&built.stack, &want.home);
    for name in fs::read_dir(built.stack.join(SKILLS)).into_iter().flatten().flatten().map(|e| e.path()) {
        for root in [SHARED, links::EXTRA_SKILLS].into_iter().filter(|_| name.is_dir()) {
            places.push((name.clone(), want.home.join(root).join(name.file_name().unwrap_or_default())));
        }
    }
    places.sort();
    let off = links::off(&want.home, &Agents::only(&want.agents));
    for (src, dst) in places {
        let known = built.rows.iter().any(|row| row["path"] == short(&dst).as_str());
        if known || !src.exists() || fs::symlink_metadata(&dst).is_ok() || off.iter().any(|o| dst.starts_with(o)) {
            continue;
        }
        let to = src.strip_prefix(&built.stack).unwrap_or(&src).display().to_string();
        built.row(&dst, "add", &to);
    }
}

fn programs(built: &mut Built, want: &Want) {
    let Some(bin) = starter() else { return };
    for (name, src) in [("whystack", Some(bin.clone())), ("whystack-mcp", clone_mcp(&bin))] {
        let Some(src) = src else { continue };
        let dst = want.home.join(".local/bin").join(name);
        let change = match fs::symlink_metadata(&dst) {
            Err(_) => "add",
            Ok(meta) if !meta.is_symlink() => {
                let why = format!("{} is a file, so whystack does not replace it.", short(&dst));
                built.left.push(Left::new(name, "command", &why));
                continue;
            }
            Ok(_) if fs::read_link(&dst).is_ok_and(|to| to == src) => continue,
            Ok(_) => "edit",
        };
        built.rows.push(json!({ "path": short(&dst), "change": change, "to": short(&src), "diff": "" }));
    }
    let on = |id: &str| want.agents.iter().any(|a| a == id) && bin_of(id).is_some();
    for agent in all().iter().filter(|a| own_plugin::top(Some(&bin)).is_some() && on(a.id())) {
        let (path, lines) = agent.own_plugin();
        built.rows.push(json!({ "path": path, "change": "add", "diff": diff(path, None, lines) }));
    }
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
    new_links(built, want);
    programs(built, want);
    all_text.extend(built.rows.iter().map(|row| format!("{} {} {}\n", row["change"], row["path"], row["to"])));
    let moves = built.moves.iter().map(|m| format!("{} {} {}\n", m.from.display(), m.skill, m.keep));
    all_text.extend(moves);
    all_text.extend(built.rules.iter().map(|r| format!("{}\n", r.display())));
    all_text.extend(built.left.iter().map(|l| format!("{} {} {}\n", l.kind, l.name, l.why)));
    built.sum = sha256(all_text.as_bytes());
    Ok(())
}
