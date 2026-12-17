use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use whystack_stack::find_stack::{self, short};

pub const OLD: Duration = Duration::from_secs(24 * 60 * 60);

pub struct Leftover {
    pub path: PathBuf,
    pub what: &'static str,
}

fn old_entries(dir: &Path, prefix: &str, now: SystemTime) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(prefix))
        .filter(|e| {
            let lock = e
                .path()
                .is_dir()
                .then(|| whystack_base::run_lock::owner_alive(&whystack_base::run_lock::lock_in(&e.path())))
                .flatten();
            let changed = e.metadata().and_then(|m| m.modified()).ok();
            lock.map_or_else(
                || changed.is_some_and(|t| now.duration_since(t).is_ok_and(|age| age > OLD)),
                |alive| !alive,
            )
        })
        .map(|e| e.path())
        .collect();
    found.sort();
    found
}

pub fn leftovers(temp: &Path, state: &Path, home: &Path, now: SystemTime) -> Vec<Leftover> {
    let list = |dir: &Path, prefix: &str, what: &'static str| -> Vec<Leftover> {
        old_entries(dir, prefix, now).into_iter().map(|path| Leftover { path, what }).collect()
    };
    let mut out = list(temp, "whystack-plan.", "a plan folder of a run that stopped");
    out.extend(list(state, "install-", "an installer script of a run that stopped"));
    out.extend(list(home, ".stack-clone.", "a stack clone of an init that stopped"));
    out.extend(list(
        &state.join("cache/registries"),
        whystack_engine::registries::STAGING,
        "a registry clone that stopped",
    ));
    out
}

pub fn cleanup(dry: bool) -> Result<Vec<String>, String> {
    let state = whystack_base::whystack_folders::state_dir()?;
    let home = find_stack::whystack_home().ok_or("cannot find your home folder")?;
    let temp = fs::canonicalize(std::env::temp_dir()).unwrap_or_else(|_| std::env::temp_dir());
    let mut said = Vec::new();
    for found in leftovers(&temp, &state, &home, SystemTime::now()) {
        if dry {
            said.push(format!("would remove {}: {}", short(&found.path), found.what));
            continue;
        }
        match super::remove_path(&found.path) {
            Ok(()) => said.push(format!("removed {}: {}", short(&found.path), found.what)),
            Err(e) => said.push(format!("warning: cannot remove {}: {e}", short(&found.path))),
        }
    }
    if said.is_empty() {
        said.push("nothing to clean up".to_string());
    }
    Ok(said)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_only_old_leftovers_of_whystack() {
        let dir = std::env::temp_dir().join(format!("whystack-cleanup-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for name in ["whystack-plan.1.0.aa", "other-plan.1", "install-9-bb.sh", ".stack-clone.77"] {
            fs::create_dir_all(dir.join(name)).unwrap();
        }
        let later = SystemTime::now() + OLD + Duration::from_secs(60);
        let found = leftovers(&dir, &dir, &dir, later);
        let names: Vec<String> =
            found.iter().map(|f| f.path.file_name().unwrap().to_string_lossy().to_string()).collect();
        assert_eq!(names, ["whystack-plan.1.0.aa", "install-9-bb.sh", ".stack-clone.77"]);
        assert!(leftovers(&dir, &dir, &dir, SystemTime::now()).is_empty());
        let lock = |name: &str| whystack_base::run_lock::lock_in(&dir.join(name));
        let held = whystack_base::run_lock::hold(&lock("whystack-plan.1.0.aa")).unwrap();
        drop(whystack_base::run_lock::hold(&lock(".stack-clone.77")).unwrap());
        let names: Vec<String> = leftovers(&dir, &dir, &dir, later)
            .iter()
            .map(|f| f.path.file_name().unwrap().to_string_lossy().to_string())
            .collect();
        assert_eq!(names, ["install-9-bb.sh", ".stack-clone.77"], "a run that still holds its lock keeps its folder");
        let names: Vec<String> = leftovers(&dir, &dir, &dir, SystemTime::now())
            .iter()
            .map(|f| f.path.file_name().unwrap().to_string_lossy().to_string())
            .collect();
        assert_eq!(names, [".stack-clone.77"], "a free lock marks a stopped run at once");
        drop(held);
        let _ = fs::remove_dir_all(&dir);
    }
}
