use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const KEEP_DAYS: u64 = 7;
const DAY: u64 = 24 * 60 * 60;
const META: &str = "meta.json";
const ITEM: &str = "skill";

fn root() -> Result<PathBuf, String> {
    crate::find_stack::whystack_home()
        .map(|home| home.join("trash"))
        .ok_or_else(|| "cannot find the whystack home folder".to_string())
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let target = to.join(entry.file_name());
        if kind.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else if kind.is_symlink() {
            std::os::unix::fs::symlink(fs::read_link(entry.path())?, &target)?;
        } else {
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

fn move_dir(from: &Path, to: &Path) -> Result<(), String> {
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    copy_dir(from, to)
        .and_then(|()| fs::remove_dir_all(from))
        .map_err(|e| format!("cannot move {}: {e}", from.display()))
}

fn deleted_at(dir: &Path) -> Option<u64> {
    let value: Value = serde_json::from_str(&fs::read_to_string(dir.join(META)).ok()?).ok()?;
    value["deleted"].as_u64()
}

fn purge(root: &Path, at: u64) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let dir = entry.path();
        if deleted_at(&dir).is_some_and(|deleted| deleted + KEEP_DAYS * DAY <= at) {
            let _ = fs::remove_dir_all(&dir);
        }
    }
}

fn put(root: &Path, folder: &Path, owner: &str, name: &str, at: u64) -> Result<String, String> {
    let first = format!("{at}-{}-{name}", owner.replace('/', "-"));
    let id = std::iter::once(first.clone())
        .chain((2..).map(|n| format!("{first}-{n}")))
        .find(|id| !root.join(id).exists())
        .unwrap_or(first);
    let dir = root.join(&id);
    fs::create_dir_all(&dir).map_err(|e| format!("cannot make the trash folder: {e}"))?;
    let meta = json!({ "owner": owner, "name": name, "deleted": at }).to_string();
    let saved = fs::write(dir.join(META), meta)
        .map_err(|e| format!("cannot write to the trash: {e}"))
        .and_then(|()| move_dir(folder, &dir.join(ITEM)));
    if let Err(error) = saved {
        let _ = fs::remove_dir_all(&dir);
        return Err(error);
    }
    Ok(id)
}

pub fn put_skill(folder: &Path, owner: &str, name: &str) -> Result<String, String> {
    let root = root()?;
    let at = now();
    purge(&root, at);
    put(&root, folder, owner, name, at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_a_skill_for_seven_days() {
        let base = std::env::temp_dir().join(format!("whystack-trash-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let root = base.join("trash");
        let folder = base.join("stack/roles/core/skills/a");
        fs::create_dir_all(folder.join("agents")).unwrap();
        fs::write(folder.join("SKILL.md"), "x").unwrap();
        fs::write(folder.join("agents/openai.yaml"), "y").unwrap();

        let id = put(&root, &folder, "roles/core", "a", 1000).unwrap();
        assert!(!folder.exists());
        assert_eq!(fs::read_to_string(root.join(&id).join("skill/agents/openai.yaml")).unwrap(), "y");

        purge(&root, 1000 + KEEP_DAYS * DAY - 1);
        assert!(root.join(&id).exists());
        purge(&root, 1000 + KEEP_DAYS * DAY);
        assert!(!root.join(&id).exists());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn keeps_two_skills_with_one_name_apart() {
        let base = std::env::temp_dir().join(format!("whystack-trash-twins-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let root = base.join("trash");
        let ids = ["one", "two"].map(|text| {
            let folder = base.join(text).join("a");
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("SKILL.md"), text).unwrap();
            put(&root, &folder, "computer", "a", 1000).unwrap()
        });
        let kept = ids.map(|id| fs::read_to_string(root.join(id).join("skill/SKILL.md")).unwrap());
        assert_eq!(kept, ["one", "two"]);
        let _ = fs::remove_dir_all(&base);
    }
}
