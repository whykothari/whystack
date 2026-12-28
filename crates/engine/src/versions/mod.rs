use crate::*;
use whystack_stack::registry::{self, lock};
use whystack_stack::stack_files::{no_links_in, stack_lock};
use whystack_stack::versions::{Baseline, Change, Compared, Yours, compare, from_json, new_texts, to_json};

mod project_versions;
#[cfg(test)]
mod tests;

pub use project_versions::{project_json, refresh_json, refresh_modes_json};

const FILE: &str = "versions.json";

fn load(stack: &Stack, state: &Path) -> Baseline {
    let saved: Value =
        fs::read_to_string(state.join(FILE)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    if saved["stack"].as_str().is_none_or(|root| Path::new(root) != stack.root) {
        return Baseline::new();
    }
    from_json(&saved["items"])
}

fn text_of_items(stack: &Stack, items: &Baseline) -> String {
    pretty(&json!({ "stack": stack.root.display().to_string(), "items": to_json(items) }))
}

struct Staged {
    path: PathBuf,
    shown: String,
    text: String,
}

fn write_all(files: &[Staged]) -> Result<(), String> {
    let old: Vec<Option<Vec<u8>>> = files.iter().map(|f| fs::read(&f.path).ok()).collect();
    for (at, file) in files.iter().enumerate() {
        let Err(e) = whystack_base::safe_write::write(&file.path, &file.text, None) else { continue };
        let mut left = Vec::new();
        for (file, old) in files[..at].iter().zip(&old).rev() {
            let back = match old {
                Some(bytes) => whystack_base::safe_write::write(&file.path, bytes, None),
                None => fs::remove_file(&file.path),
            };
            if back.is_err() {
                left.push(file.shown.as_str());
            }
        }
        let note = if left.is_empty() { String::new() } else { format!(". Not put back: {}", left.join(", ")) };
        return Err(format!("cannot write {}, so no version changed: {e}{note}", file.shown));
    }
    Ok(())
}

fn save(stack: &Stack, state: &Path, items: &Baseline) -> Result<(), String> {
    fs::create_dir_all(state).map_err(|e| format!("cannot make the state folder: {e}"))?;
    write_all(&[Staged { path: state.join(FILE), shown: FILE.into(), text: text_of_items(stack, items) }])
}

pub fn pending(env: &Env) -> Compared {
    compare(&env.stack, load(&env.stack, &env.state))
}

pub fn record(stack: &Stack, state: &Path) -> Result<(), String> {
    let old = load(stack, state);
    let new = compare(stack, old.clone()).recorded();
    if new == old { Ok(()) } else { save(stack, state, &new) }
}

fn steps(changes: &[Change]) -> String {
    changes.iter().map(|c| format!("{} {} to {}", c.name, c.from, c.to)).collect::<Vec<_>>().join(", ")
}

fn say_steps(changes: &[Change], start: &str) -> Vec<Line> {
    if changes.is_empty() { Vec::new() } else { vec![Line::Say(format!("{start}: {}", steps(changes)))] }
}

fn moved(yours: &[Yours], verb: &str) -> Vec<Line> {
    yours.iter().map(|y| Line::Say(moved_text(y, verb))).collect()
}

pub fn moved_text(item: &Yours, verb: &str) -> String {
    format!("you edited {}, so it {verb} yours. {} no longer updates it", item.name, item.shop)
}

pub fn say_pending<X: Default>(ctx: &mut Ctx<X>) {
    let found = pending(&ctx.env);
    ctx.out.extend(say_steps(&found.changes, "would set new versions"));
    ctx.out.extend(moved(&found.yours, "becomes"));
}

pub fn settle(stack: &Stack, state: &Path) -> Result<Vec<Line>, String> {
    let old = load(stack, state);
    let compared = compare(stack, old.clone());
    let items = compared.settled();
    if compared.is_empty() {
        if items != old {
            save(stack, state, &items)?;
        }
        return Ok(Vec::new());
    }
    let mut files = Vec::new();
    if let Some(rows) = compared.rows_left(stack)? {
        files.push(Staged { path: stack.root.join(lock::FILE), shown: lock::FILE.into(), text: lock::text(&rows) });
    }
    for change in &compared.changes {
        for (shown, text) in new_texts(stack, change)? {
            let path = stack.root.join(&shown);
            no_links_in(&stack.root, &path)?;
            files.push(Staged { path, shown, text });
        }
    }
    fs::create_dir_all(state).map_err(|e| format!("cannot make the state folder: {e}"))?;
    files.push(Staged { path: state.join(FILE), shown: FILE.into(), text: text_of_items(stack, &items) });
    write_all(&files)?;
    let mut out = say_steps(&compared.changes, "set new versions");
    out.extend(moved(&compared.yours, "is now"));
    out.extend(copy_stale(stack));
    Ok(out)
}

fn copy_stale(stack: &Stack) -> Vec<Line> {
    registry::stale_modes(stack)
        .into_iter()
        .filter_map(|mode| registry::refresh(stack, &[mode]).err())
        .map(|e| Line::Say(format!("warning: {e}")))
        .collect()
}

pub fn settle_now() -> Result<Vec<Line>, String> {
    let _lock = stack_lock()?;
    let env = Env::load()?;
    settle(&env.stack, &env.state)
}
