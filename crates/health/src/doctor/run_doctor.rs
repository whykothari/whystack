use super::Check;
use crate::programs::program_versions;
use whystack_engine::mode::forget_worktrees;
use whystack_engine::utils::{change_history, staged_files};
use whystack_stack::find_stack::{self, short};
use whystack_base::{run_program, database, encryption};
use std::path::Path;

pub fn home(home: &Path) -> Check {
    if home.join("roles").is_dir() {
        return Check::fail("home", format!("{} holds a stack in the old layout. Run whystack migrate", short(home)));
    }
    if home.is_dir() {
        Check::ok("home", short(home))
    } else {
        Check::warn("home", format!("{} is not made yet. Run whystack init", short(home)))
    }
}

pub fn stack(found: Result<&Path, &str>) -> Check {
    match found {
        Ok(dir) if dir.join("roles").is_dir() => Check::ok("stack", short(dir)),
        Ok(dir) => Check::fail("stack", format!("{} has no roles/ folder. Run whystack init", short(dir))),
        Err(e) => Check::fail("stack", e.to_string()),
    }
}

pub fn state(dir: &Path) -> Check {
    if !dir.exists() {
        return Check::ok("state", format!("{} is not made yet. The first change makes it", short(dir)));
    }
    if staged_files::writable(dir) {
        Check::ok("state", short(dir))
    } else {
        Check::fail("state", format!("{} is read-only, so whystack cannot keep a record or an undo", short(dir)))
    }
}

pub fn records(dir: &Path) -> Vec<Check> {
    if !dir.join(database::FILE).is_file() {
        return vec![Check::ok("store", "no change yet")];
    }
    let db = match database::open_in(dir) {
        Ok(db) => db,
        Err(e) => return vec![Check::fail("store", e)],
    };
    let cut = change_history::pending(&db).map(|p| p.len()).unwrap_or(0);
    let mut out = vec![if cut == 0 {
        Check::ok("store", "opens, and no apply is cut short")
    } else {
        Check::warn("store", format!("{cut} applies were cut short. The next change rolls them back"))
    }];
    if forget_worktrees::any_gone(&db) {
        out.push(Check::warn("worktrees", "a worktree with a mode is gone. Run whystack cleanup"));
    }
    out
}

pub fn vault_key(dir: &Path) -> Check {
    if encryption::off() {
        return Check::warn("vault", "WHYSTACK_VAULT is off, so old settings are saved with no seal");
    }
    match encryption::key_exists(dir) {
        Ok(true) => Check::ok("vault", "the vault key is in the Keychain or secret-tool"),
        Ok(false) => Check::ok("vault", "no vault key yet. The first change makes it"),
        Err(e) => Check::fail("vault", format!("cannot read the vault key: {e}")),
    }
}

pub fn git() -> Check {
    match run_program::find("git") {
        Some(path) => Check::ok("git", short(&path)),
        None => Check::fail("git", "git is not on PATH. whystack needs it for the stack and for project tops"),
    }
}

pub fn versions(own: (&str, &str), other: &str) -> Check {
    if program_versions::from_clone(own.1) {
        return Check::ok("versions", format!("{} {} is a build from a clone, so whystack does not compare it with {other}", own.0, own.1));
    }
    let Some(program) = program_versions::sibling(other) else {
        return Check::warn("versions", format!("{} is {}. {other} is not on this computer", own.0, own.1));
    };
    let Some(found) = program_versions::version_of(&program) else {
        return Check::warn("versions", format!("{} does not tell its version, so it can be older than {} {}. Run whystack self-update", short(&program), own.0, own.1));
    };
    match program_versions::mismatch(own, (other, &found)) {
        Some(said) => Check::fail("versions", said),
        None => Check::ok("versions", format!("{} and {other} are both {found}", own.0)),
    }
}

pub fn doctor(own: (&str, &str), other: &str) -> Vec<Check> {
    let mut out = Vec::new();
    match find_stack::whystack_home() {
        Some(dir) => out.push(home(&dir)),
        None => out.push(Check::fail("home", "cannot find your home folder")),
    }
    let found = find_stack::root();
    out.push(stack(found.as_deref().map_err(|_| "no stack found. Run whystack init to make ~/.whystack/stack, or whystack ui")));
    match whystack_base::whystack_folders::state_dir() {
        Ok(dir) => {
            out.push(state(&dir));
            out.extend(records(&dir));
            out.push(vault_key(&dir));
        }
        Err(e) => out.push(Check::fail("state", e)),
    }
    out.push(git());
    out.push(versions(own, other));
    out
}

#[cfg(test)]
mod tests {
    use super::super::Level;
    use super::*;

    #[test]
    fn names_the_old_layout_and_a_missing_home() {
        let dir = std::env::temp_dir().join(format!("whystack-doctor-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(home(&dir).level, Level::Warn);
        std::fs::create_dir_all(dir.join("stack/roles")).unwrap();
        assert_eq!(home(&dir).level, Level::Ok);
        assert_eq!(stack(Ok(&dir.join("stack"))).level, Level::Ok);
        assert_eq!(stack(Ok(&dir)).level, Level::Fail);
        std::fs::create_dir_all(dir.join("roles")).unwrap();
        let old = home(&dir);
        assert!(old.level == Level::Fail && old.detail.contains("whystack migrate"));
        assert_eq!(records(&dir.join("state"))[0].detail, "no change yet");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_check_prints_one_line() {
        assert_eq!(Check::ok("git", "/usr/bin/git").line(), "ok   git: /usr/bin/git");
        assert_eq!(Check::fail("stack", "no stack found").line(), "FAIL stack: no stack found");
    }
}
