use super::*;
use crate::plugins::adapters;
use whystack_base::safe_write;
use whystack_providers::{agents::connected_agents, device};
use whystack_stack::skills::put_skill;
use whystack_stack::stack_files::{MAX_FILE, check_syntax, parse, text_of};

pub fn plugin_json(body: &str) -> Result<String, String> {
    let value = parse(body)?;
    let (agent, id) = (text_of(&value, "agent")?, text_of(&value, "id")?);
    let on = value["on"].as_bool().ok_or("on is missing")?;
    let adapter = adapters::find(agent).ok_or_else(|| format!("the page cannot change plugins in {agent}"))?;
    connected_agents::require(agent)?;
    if !device::has_plugin(agent, id)? {
        return Err(format!("{id} is not installed in {agent}"));
    }
    let home = whystack_stack::find_stack::home().ok_or("cannot find your home folder")?;
    adapter.set_every(&home, id, on)?;
    Ok(json!({ "ok": true }).to_string())
}

pub fn remove_skill(skill: &device::OwnSkill) -> Result<(), String> {
    let (links, folders): (Vec<_>, Vec<_>) = skill.places.iter().partition(|place| place.is_symlink());
    for link in links {
        fs::remove_file(link).map_err(|e| format!("cannot remove {}: {e}", link.display()))?;
    }
    if !folders.is_empty() {
        put_skill(&skill.folder, "computer", &skill.name)?;
    }
    Ok(())
}

pub fn remove_skill_json(body: &str) -> Result<String, String> {
    let value = parse(body)?;
    remove_skill(&device::own_skill(text_of(&value, "path")?)?)?;
    Ok(json!({ "ok": true }).to_string())
}

pub fn replace_file(full: &Path, now: &str, path: &str, was: &str, text: &str) -> Result<(), String> {
    if now != was {
        return Err(format!("{path} changed after you opened it. Copy your text, then open the file again."));
    }
    if text.len() > MAX_FILE {
        return Err("the text is too large".to_string());
    }
    check_syntax(path, text)?;
    safe_write::write(full, text, None).map_err(|e| format!("cannot write {path}: {e}"))
}

pub fn write_file_json(body: &str) -> Result<String, String> {
    let value = parse(body)?;
    let path = text_of(&value, "path")?;
    let (full, now) = device::editable_file(path)?;
    replace_file(&full, &now, path, text_of(&value, "was")?, text_of(&value, "text")?)?;
    Ok(json!({ "ok": true }).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("whystack-setup-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn removes_only_the_links_of_a_linked_skill() {
        let dir = temp("links");
        let folder = dir.join("repo/note");
        fs::create_dir_all(&folder).unwrap();
        let place = dir.join("note");
        std::os::unix::fs::symlink(&folder, &place).unwrap();
        remove_skill(&device::OwnSkill { name: "note".into(), folder: folder.clone(), places: vec![place.clone()] })
            .unwrap();
        assert!(!place.is_symlink());
        assert!(folder.is_dir());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn keeps_a_file_that_changed_or_is_not_valid() {
        let dir = temp("files");
        let file = dir.join("settings.json");
        fs::write(&file, "{}").unwrap();
        assert!(replace_file(&file, "{}", "settings.json", "{ }", "[]").is_err());
        assert!(replace_file(&file, "{}", "settings.json", "{}", "{").is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "{}");
        replace_file(&file, "{}", "settings.json", "{}", "[]").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "[]");
        fs::remove_dir_all(&dir).unwrap();
    }
}
