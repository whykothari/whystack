use super::*;
use crate::device::{Link, restore};

fn status() -> Value {
    serde_json::from_str(&restore::status_json().unwrap()).unwrap()
}

fn put_back() -> Vec<String> {
    let done = restore::everything().unwrap();
    assert_eq!(done.error, None);
    crate::texts(&done.said)
}

fn link() {
    let done = crate::apply(&Link { dry: false }, None);
    assert!(done.ok, "{}", crate::lines(&done.out));
}

fn more_skills(home: &Path) {
    skill(home, ".whystack/stack/skills", "later", "five");
    let core = home.join(".whystack/stack/roles/core/core/core.toml");
    let text = fs::read_to_string(&core).unwrap();
    fs::write(&core, text.replacen("skills = [", "skills = [\"later\", ", 1)).unwrap();
}

#[test]
fn restore_puts_the_first_files_back_after_later_changes() {
    child("restore::later");
}

#[test]
#[ignore = "runs in its own process with a made-up home"]
fn later() {
    let (home, want) = here();
    fill(&home);
    let before = state_of(&home);
    assert_eq!(status()["state"], "none");
    apply(&want, None).unwrap();
    more_skills(&home);
    link();
    let linked = state_of(&home);
    let now = status();
    assert_eq!((&now["state"], &now["late"], &now["settings"]), (&json!("ready"), &json!(false), &json!(4)));

    assert_eq!(put_back().len(), 1);
    assert_eq!(state_of(&home), before);
    assert_eq!(status()["state"], "restored");
    assert!(home.join(".whystack/stack/skills/later/SKILL.md").is_file());

    restore::back_json().unwrap();
    assert_eq!(state_of(&home), linked);
    assert_eq!(status()["since"], now["since"]);
    assert!(restore::back_json().is_err());
    put_back();
    assert_eq!(state_of(&home), before);
}

#[test]
fn restore_keeps_what_the_user_changed_later() {
    child("restore::edited");
}

#[test]
#[ignore = "runs in its own process with a made-up home"]
fn edited() {
    let (home, want) = here();
    fill(&home);
    let before = state_of(&home);
    apply(&want, None).unwrap();
    let settings = home.join(".claude/settings.json");
    let mut value = read_json(&settings).unwrap();
    value["theme"] = json!("dark");
    fs::write(&settings, value.to_string()).unwrap();
    link();
    let config = home.join(".codex/config.toml");
    let text = fs::read_to_string(&config).unwrap();
    fs::write(&config, format!("{text}\n[projects.\"/work/a\"]\ntrust_level = \"trusted\"\n")).unwrap();
    let rules = home.join(".codex/AGENTS.md");
    fs::remove_file(&rules).unwrap();
    fs::write(&rules, "mine\n").unwrap();

    let said = put_back();
    assert!(said.iter().any(|line| line.contains("AGENTS.md changed after whystack wrote it")), "{said:?}");
    let mut old: Value = serde_json::from_str(&before[&settings]).unwrap();
    old["theme"] = json!("dark");
    assert_eq!(read_json(&settings).unwrap(), old);
    let old = format!("{}\n[projects.\"/work/a\"]\ntrust_level = \"trusted\"\n", before[&config]);
    assert_eq!(fs::read_to_string(&config).unwrap(), old);
    assert_eq!(fs::read_to_string(&rules).unwrap(), "mine\n");
}

#[test]
fn restore_helps_a_setup_from_before_the_day_one_copy() {
    child("restore::old_setup");
}

#[test]
#[ignore = "runs in its own process with a made-up home"]
fn old_setup() {
    let (home, want) = here();
    fill(&home);
    let before = state_of(&home);
    apply(&want, None).unwrap();
    let state = whystack_base::whystack_folders::state_dir().unwrap();
    whystack_base::database::open_in(&state).unwrap().execute("DELETE FROM day_one", []).unwrap();
    assert_eq!((status()["late"].clone(), status()["settings"].clone()), (json!(true), json!(0)));
    put_back();
    let now = state_of(&home);
    let settings = [".claude/settings.json", ".claude.json", ".codex/config.toml", ".codex/hooks.json"];
    let left: Vec<_> = before.keys().chain(now.keys()).filter(|k| before.get(*k) != now.get(*k)).collect();
    assert!(left.iter().all(|path| settings.iter().any(|s| path.ends_with(s))), "{left:?}");
}
