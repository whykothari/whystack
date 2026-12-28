use std::fs;
use std::path::{Path, PathBuf};
use whystack_base::{database, encryption};
use whystack_engine::device::adapters;
use whystack_engine::mode::ModeAsk;
use whystack_engine::mode::project_modes::{self, ProjectMode};
use whystack_engine::{self as engine, device::Unlink};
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
    let mut rows: Vec<ProjectMode> = if state.join(database::FILE).is_file() {
        project_modes::all(&database::open_in(state)?)?.into_iter().filter(ProjectMode::has_mode).collect()
    } else {
        Vec::new()
    };
    rows.sort_by_key(|row| row.worktree.is_none());
    let (projects, gone) = rows.into_iter().map(|row| row.dir).partition(|dir| dir.is_dir());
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
        said.push(format!("keeps {}. It holds your files from before the first link", short(&state.join(KEPT))));
    }
    let files: Vec<String> = find_stack::home()
        .map(|home| adapters::all().iter().map(|a| short(&a.settings(&home))).collect())
        .unwrap_or_default();
    if !files.is_empty() {
        said.push(format!(
            "keeps {} as they are. whystack link merged settings into them, and whystack holds no old copy",
            files.join(" and ")
        ));
    }
    said.push("keeps the programs whystack-cli, whystack-ui, and whystack-mcp. Remove them from ~/.local/bin, and remove ~/.local/share/whystack".to_string());
    said
}

fn plan(found: &Found, state: &Path, stack: Option<&Path>) -> Vec<String> {
    let mut said: Vec<String> =
        found.projects.iter().map(|dir| format!("would take the mode out of {}", short(dir))).collect();
    match stack.map(|_| engine::plan(&Unlink, false)) {
        Some(Ok(plan)) => {
            said.push(format!("would remove {} links from the agent folders to the stack", plan.acts.len()));
            said.extend(
                plan.changes
                    .iter()
                    .filter(|c| !c.real.starts_with(state))
                    .map(|c| format!("would take the skills that whystack turned off out of {}", short(&c.real))),
            );
        }
        Some(Err(e)) => said.push(format!("cannot look for links to the stack: {e}")),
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
    for dir in &found.projects {
        let ask = ModeAsk { name: Some("none".to_string()), dir: dir.clone(), ..Default::default() };
        let outcome = engine::apply(&ask, None);
        done.said.extend(crate::texts(&outcome.out));
        if !outcome.ok {
            return Ok(stop(done, format!("cannot take the mode out of {}", short(dir))));
        }
    }
    if !found.gone.is_empty() {
        let outcome =
            engine::apply(&whystack_engine::mode::forget_worktrees::Forget { quiet: false, strict: true }, None);
        done.said.extend(crate::texts(&outcome.out));
        if !outcome.ok {
            return Ok(stop(done, "cannot remove the agent entries of the gone worktrees".to_string()));
        }
    }
    for dir in &found.gone {
        done.said.push(format!("{} is gone, so whystack has no settings to put back there", short(dir)));
    }
    if stack.is_some() {
        let outcome = engine::apply(&Unlink, None);
        done.said.extend(crate::texts(&outcome.out));
        if !outcome.ok {
            return Ok(stop(done, "cannot remove the links to the stack".to_string()));
        }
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
    let _ = fs::remove_dir(&state);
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
        assert!(said[0].contains("backup") && said.len() == 3);
        let _ = fs::remove_dir_all(&state);
    }
}
