use std::fs;
use std::path::{Path, PathBuf};
use whystack_base::{database, encryption};
use whystack_engine::device::{Restore, restore};
use whystack_stack::find_stack::{self, short};

const KEPT: &str = "backup";

pub struct Found {
    pub projects: Vec<PathBuf>,
    pub gone: Vec<PathBuf>,
    pub state: Vec<PathBuf>,
    pub key: bool,
}

#[derive(Default)]
pub struct Purged {
    pub said: Vec<String>,
    pub error: Option<String>,
}

pub fn find(state: &Path) -> Result<Found, String> {
    let (projects, gone) = if state.join(database::FILE).is_file() {
        restore::mode_folders(&database::open_in(state)?)?
    } else {
        (Vec::new(), Vec::new())
    };
    let mut entries: Vec<PathBuf> = fs::read_dir(state)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().is_none_or(|n| n != KEPT))
        .collect();
    entries.sort();
    Ok(Found { projects, gone, state: entries, key: encryption::key_exists(state).unwrap_or(false) })
}

fn kept(state: &Path, stack: Option<&Path>) -> Vec<String> {
    let mut said = Vec::new();
    if let Some(stack) = stack {
        said.push(format!("keeps the stack {}. It is yours", short(stack)));
    }
    if state.join(KEPT).is_dir() {
        said.push(format!("keeps {}. It holds the files that whystack did not put back", short(&state.join(KEPT))));
    }
    said.push("keeps the programs whystack-cli, whystack-ui, and whystack-mcp. Remove them from ~/.local/bin, and remove ~/.local/share/whystack".to_string());
    said
}

fn plan(found: &Found, state: &Path, stack: Option<&Path>) -> Vec<String> {
    let mut said: Vec<String> =
        found.projects.iter().map(|dir| format!("would take the mode out of {}", short(dir))).collect();
    match stack.map(|_| whystack_engine::plan(&Restore::default(), false)) {
        Some(Ok(plan)) => {
            said.extend(plan.acts.iter().map(|act| format!("would {}", act.shown())));
            said.extend(
                plan.changes
                    .iter()
                    .filter(|c| !c.real.starts_with(state))
                    .map(|c| format!("would put {} back as it was before whystack", short(&c.real))),
            );
        }
        Some(Err(e)) => said.push(format!("cannot look for the files that whystack changed: {e}")),
        None => said.push("no stack found, so whystack does not look for links to it".to_string()),
    }
    if !found.state.is_empty() {
        said.push(format!(
            "would remove {} files and folders in {}: the records, the undo copies, and the locks",
            found.state.len(),
            short(state)
        ));
    }
    if found.key {
        said.push("would remove the vault key from the Keychain or secret-tool".to_string());
    }
    said.extend(kept(state, stack));
    said.push("nothing changed. Run whystack purge --yes to do it. It has no undo".to_string());
    said
}

fn stop(mut done: Purged, why: String) -> Purged {
    done.error = Some(format!("{why}, so whystack stopped. The state folder and the undo records are still there"));
    done
}

fn drop_empty(dir: &Path) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            drop_empty(&entry.path());
        }
    }
    let _ = fs::remove_dir(dir);
}

pub fn purge(yes: bool) -> Result<Purged, String> {
    let state = whystack_base::whystack_folders::state_dir()?;
    let _purge = if yes { Some(whystack_base::purge_lock::hold(&state)?) } else { None };
    let found = find(&state)?;
    let stack = find_stack::root().ok();
    if stack.is_none() && !found.projects.is_empty() {
        return Err(format!(
            "no stack found, so whystack cannot put the settings of {} projects back. Run whystack init, then run whystack purge again",
            found.projects.len()
        ));
    }
    if !yes {
        return Ok(Purged { said: plan(&found, &state, stack.as_deref()), error: None });
    }
    let mut done = Purged::default();
    if stack.is_some() {
        let back = restore::everything()?;
        done.said.extend(crate::texts(&back.said));
        if let Some(why) = back.error {
            return Ok(stop(done, why));
        }
    }
    for dir in &found.gone {
        done.said.push(format!("{} is gone, so whystack has no settings to put back there", short(dir)));
    }
    let left = match find(&state) {
        Ok(found) => found.state,
        Err(e) => return Ok(stop(done, e)),
    };
    for path in &left {
        match super::remove_path(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Ok(stop(done, format!("cannot remove {}: {e}", short(path))));
            }
            _ => {}
        }
    }
    drop_empty(&state);
    encryption::forget_key(&state);
    done.said.push(format!("removed the records, the undo copies, and the vault key of {}", short(&state)));
    done.said.extend(kept(&state, stack.as_deref()));
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_state_files_and_keeps_the_backup() {
        let state = std::env::temp_dir().join(format!("whystack-purge-{}", std::process::id()));
        let _ = fs::remove_dir_all(&state);
        fs::create_dir_all(state.join("backup/20260101")).unwrap();
        fs::write(state.join("changelog"), "").unwrap();
        fs::write(state.join("engine.lock"), "").unwrap();
        let found = find(&state).unwrap();
        let names: Vec<String> =
            found.state.iter().map(|p| p.file_name().unwrap().to_string_lossy().to_string()).collect();
        assert_eq!(names, ["changelog", "engine.lock"]);
        assert!(found.projects.is_empty() && found.gone.is_empty());
        let said = kept(&state, None);
        assert!(said[0].contains("backup") && said.len() == 2);
        let _ = fs::remove_dir_all(&state);
    }
}
