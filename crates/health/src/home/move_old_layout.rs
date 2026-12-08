use whystack_stack::find_stack::{self, short};
use std::fs;
use std::path::{Path, PathBuf};

const KEEP: [&str; 2] = ["state", "stack"];

pub fn old_layout(home: &Path) -> bool {
    home.join("roles").is_dir() && !home.join("stack").exists()
}

fn entries(home: &Path) -> Result<Vec<PathBuf>, String> {
    let mut found: Vec<PathBuf> = fs::read_dir(home)
        .map_err(|e| format!("cannot read {}: {e}", short(home)))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            !KEEP.contains(&name.as_str()) && !name.starts_with(".stack-")
        })
        .collect();
    found.sort();
    Ok(found)
}

fn move_all(found: &[PathBuf], into: &Path) -> Result<(), String> {
    for (n, path) in found.iter().enumerate() {
        let name = path.file_name().unwrap_or_default();
        if let Err(e) = fs::rename(path, into.join(name)) {
            for back in &found[..n] {
                let _ = fs::rename(into.join(back.file_name().unwrap_or_default()), back);
            }
            return Err(format!("cannot move {}: {e}. Nothing changed", short(path)));
        }
    }
    Ok(())
}

pub fn migrate_in(home: &Path, dry: bool) -> Result<Vec<String>, String> {
    if !old_layout(home) {
        return Ok(vec!["nothing to migrate".to_string()]);
    }
    let found = entries(home)?;
    let stack = home.join("stack");
    if dry {
        return Ok(vec![format!("would move {} files and folders from {} to {}", found.len(), short(home), short(&stack))]);
    }
    let new = home.join(format!(".stack-move.{}", std::process::id()));
    fs::create_dir(&new).map_err(|e| format!("cannot make {}: {e}", short(&new)))?;
    if let Err(e) = move_all(&found, &new) {
        let _ = fs::remove_dir(&new);
        return Err(e);
    }
    fs::rename(&new, &stack).map_err(|e| format!("cannot make {}: {e}", short(&stack)))?;
    Ok(vec![
        format!("moved the stack from {} to {}", short(home), short(&stack)),
        "run whystack link, so the agent files point at the new place".to_string(),
    ])
}

pub fn migrate(dry: bool) -> Result<Vec<String>, String> {
    let home = find_stack::whystack_home().ok_or("cannot find your home folder")?;
    migrate_in(&home, dry)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_an_old_layout_into_stack() {
        let home = std::env::temp_dir().join(format!("whystack-migrate-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(home.join("roles/core")).unwrap();
        fs::create_dir_all(home.join("state")).unwrap();
        fs::create_dir_all(home.join(".git")).unwrap();
        fs::write(home.join("README.md"), "mine\n").unwrap();
        assert!(migrate_in(&home, true).unwrap()[0].starts_with("would move 3 "));
        assert!(home.join("roles").is_dir());
        migrate_in(&home, false).unwrap();
        assert!(home.join("stack/roles/core").is_dir() && home.join("stack/.git").is_dir());
        assert_eq!(fs::read_to_string(home.join("stack/README.md")).unwrap(), "mine\n");
        assert!(home.join("state").is_dir() && !home.join("roles").exists());
        assert_eq!(migrate_in(&home, false).unwrap(), ["nothing to migrate"]);
        let _ = fs::remove_dir_all(&home);
    }
}
