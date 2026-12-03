use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const KEEP_DAYS: u64 = 7;
const DAY: u64 = 24 * 60 * 60;
const META: &str = "meta.json";
const ITEM: &str = "skill";

fn root() -> Result<PathBuf, String> {
    crate::setup::whystack_home()
        .map(|home| home.join("trash"))
        .ok_or_else(|| "cannot find the whystack home folder".to_string())
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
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

fn meta(dir: &Path) -> Option<Value> {
    let value: Value = serde_json::from_str(&fs::read_to_string(dir.join(META)).ok()?).ok()?;
    (value["owner"].is_string() && value["name"].is_string() && value["deleted"].is_u64())
        .then_some(value)
}

fn purge(root: &Path, at: u64) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let dir = entry.path();
        if let Some(value) = meta(&dir)
            && value["deleted"].as_u64().unwrap_or(at) + KEEP_DAYS * DAY <= at
        {
            let _ = fs::remove_dir_all(&dir);
        }
    }
}

fn entries(root: &Path, at: u64) -> Vec<Value> {
    let mut list: Vec<Value> = fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let value = meta(&entry.path())?;
            let deleted = value["deleted"].as_u64()?;
            let left = (deleted + KEEP_DAYS * DAY).saturating_sub(at).div_ceil(DAY);
            Some(json!({
                "id": entry.file_name().to_string_lossy(),
                "owner": value["owner"],
                "name": value["name"],
                "deleted": deleted,
                "daysLeft": left,
            }))
        })
        .collect();
    list.sort_by_key(|item| std::cmp::Reverse(item["deleted"].as_u64()));
    list
}

fn put(root: &Path, folder: &Path, owner: &str, name: &str, at: u64) -> Result<String, String> {
    let id = format!("{at}-{}-{name}", owner.replace('/', "-"));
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

fn take(root: &Path, id: &str) -> Result<(PathBuf, String, String), String> {
    if id.is_empty() || id.contains(['/', '\\']) || id.starts_with('.') {
        return Err("not a trash item".to_string());
    }
    let dir = root.join(id);
    let value = meta(&dir).ok_or("the trash has no such item")?;
    let text = |key: &str| value[key].as_str().unwrap_or_default().to_string();
    Ok((dir, text("owner"), text("name")))
}

pub fn put_skill(folder: &Path, owner: &str, name: &str) -> Result<String, String> {
    let root = root()?;
    let at = now();
    purge(&root, at);
    put(&root, folder, owner, name, at)
}

pub fn skill_trash_json() -> Result<String, String> {
    let root = root()?;
    let at = now();
    purge(&root, at);
    Ok(json!({ "items": entries(&root, at), "keepDays": KEEP_DAYS }).to_string())
}

pub fn restore_skill(
    id: &str,
    target: impl Fn(&str, &str) -> Result<PathBuf, String>,
) -> Result<(String, String), String> {
    let (dir, owner, name) = take(&root()?, id)?;
    let to = target(&owner, &name)?;
    if to.exists() {
        return Err(format!("{owner} already has a skill named {name}"));
    }
    move_dir(&dir.join(ITEM), &to)?;
    let _ = fs::remove_dir_all(&dir);
    Ok((owner, name))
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
        assert_eq!(
            fs::read_to_string(root.join(&id).join("skill/agents/openai.yaml")).unwrap(),
            "y"
        );

        let list = entries(&root, 1000 + DAY);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0]["owner"], "roles/core");
        assert_eq!(list[0]["daysLeft"], 6);

        purge(&root, 1000 + KEEP_DAYS * DAY - 1);
        assert_eq!(entries(&root, 1000).len(), 1);
        purge(&root, 1000 + KEEP_DAYS * DAY);
        assert!(entries(&root, 1000).is_empty());

        assert!(take(&root, "../x").is_err());
        assert!(take(&root, "").is_err());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn gives_a_skill_back() {
        let base = std::env::temp_dir().join(format!("whystack-trash-back-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let root = base.join("trash");
        let folder = base.join("skills/b");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("SKILL.md"), "z").unwrap();
        let id = put(&root, &folder, "tools/t", "b", 5).unwrap();
        let (dir, owner, name) = take(&root, &id).unwrap();
        assert_eq!((owner.as_str(), name.as_str()), ("tools/t", "b"));
        move_dir(&dir.join(ITEM), &folder).unwrap();
        assert_eq!(fs::read_to_string(folder.join("SKILL.md")).unwrap(), "z");
        let _ = fs::remove_dir_all(&base);
    }
}
