use super::*;
use crate::device::{Link, restore};
use crate::mode::ModeAsk;
use crate::utils::{day_one, first_state};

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

fn mode(dir: &Path, name: &str) {
    let ask = ModeAsk { name: Some(name.to_string()), dir: dir.to_path_buf(), yes: true, ..Default::default() };
    let done = crate::apply(&ask, None);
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

#[test]
fn bring_back_keeps_a_role_picked_after_the_restore() {
    child("restore::picked");
}

#[test]
#[ignore = "runs in its own process with a made-up home"]
fn picked() {
    let (home, want) = here();
    fill(&home);
    apply(&want, None).unwrap();
    let dirs = ["same", "other"].map(|name| home.join("work").join(name));
    for dir in &dirs {
        fs::create_dir_all(dir.join(".git")).unwrap();
        mode(dir, "core");
    }
    let had = state_of(&dirs[0]);
    assert!(!had.is_empty());
    put_back();
    assert!(state_of(&dirs[0]).is_empty(), "{:?}", state_of(&dirs[0]));
    mode(&dirs[1], "core");
    mode(&dirs[1], "none");

    let back: Value = serde_json::from_str(&restore::back_json().unwrap()).unwrap();
    assert_eq!(state_of(&dirs[0]), had);
    assert!(state_of(&dirs[1]).is_empty());
    assert!(back["stays"].to_string().contains("other changed after the restore"), "{back}");
}

#[test]
fn restore_waits_for_a_file_that_cannot_be_read() {
    child("restore::locked");
}

#[test]
#[ignore = "runs in its own process with a made-up home"]
fn locked() {
    let (home, want) = here();
    fill(&home);
    let before = state_of(&home);
    apply(&want, None).unwrap();
    let settings = home.join(".claude/settings.json");
    let open = |mode| fs::set_permissions(&settings, fs::Permissions::from_mode(mode)).unwrap();
    open(0o000);
    let linked = state_of(&home.join(".codex"));
    let done = restore::everything().unwrap();
    assert!(done.error.is_some());
    assert!(crate::lines(&done.said).contains("cannot read ~/.claude/settings.json"));
    assert_eq!(state_of(&home.join(".codex")), linked);
    open(0o600);
    put_back();
    assert_eq!(state_of(&home), before);
}

#[test]
fn restore_says_when_the_stack_folder_is_gone() {
    child("restore::no_stack");
}

#[test]
#[ignore = "runs in its own process with a made-up home"]
fn no_stack() {
    let (home, want) = here();
    fill(&home);
    apply(&want, None).unwrap();
    fs::rename(home.join(".whystack/stack"), home.join("moved")).unwrap();
    assert!(restore::status_json().unwrap_err().contains("cannot find your stack folder"));
    assert!(restore::everything().err().unwrap().contains("cannot find your stack folder"));
}

#[test]
fn a_file_that_cannot_be_read_now_stays_as_it_is() {
    let text = |t: &str| first_state::Was::Text(t.into(), 0o600);
    let row = first_state::Row { path: "/a".into(), base: text("one"), last: text("two"), folders: Vec::new() };
    assert_eq!(row.back(&first_state::Was::Lost), first_state::Was::Lost);
    assert_eq!(row.back(&text("two")), text("one"));
}

#[test]
fn a_market_from_a_repository_has_a_name_to_remove_it_by() {
    let named = |from: &str| {
        let args = ["plugin", "marketplace", "add", from].map(String::from);
        day_one::plugin_of("claude", &args).map(|(plugin, _)| (plugin.name, plugin.off.join(" ")))
    };
    let want = ("claude marketplace shop".to_string(), "plugin marketplace remove shop".to_string());
    assert_eq!(named("owner/shop"), Some(want));
    assert_eq!(named("/no/such/folder"), None);
    assert_eq!(named("https://example.com/shop.git"), None);
}
