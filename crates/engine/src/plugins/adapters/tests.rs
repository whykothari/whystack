use super::project_lists::{Skill, skill_file, switch_skill};
use super::*;
use copy_folder::{clear_grok, switch_grok};
use other_cli::clear_agy;
use whystack_providers::plugins::skill_path;

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("whystack-switch-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn round_trip(agent: &str, file: &str, before: &str) -> String {
    let root = temp(agent);
    let (home, dir) = (root.join("home"), root.join("p"));
    write(&home.join(".agents/skills/note/SKILL.md"), "---\nname: note\n---\n");
    write(&home.join(".pi/agent/settings.json"), r#"{"defaultProjectTrust":"always"}"#);
    let file = dir.join(file);
    write(&file, before);
    assert_eq!(skill_file(agent, &dir), Some(file.clone()));
    let state = || skill_path(agent, &home, &dir, "note").unwrap();
    let (path, on) = state();
    assert!(on, "{agent}");
    let skill = Skill { name: "note", path: &path };
    let off = switch_skill(agent, (&home, &dir), before, &skill, false).unwrap();
    write(&file, &off);
    assert!(!state().1, "{agent}: {off}");
    assert_eq!(switch_skill(agent, (&home, &dir), &off, &skill, false).unwrap(), off);
    assert_eq!(switch_skill(agent, (&home, &dir), &off, &skill, true).unwrap(), before);
    assert!(switch_skill(agent, (&home, &dir), "{ broken", &skill, false).is_err());
    fs::remove_dir_all(root).unwrap();
    off
}

#[test]
fn copilot_turns_a_skill_off_in_its_local_settings() {
    for agent in ["copilot", "vscode"] {
        let own = "{\n  \"disabledSkills\": [\"mine\"],\n  \"theme\": \"x\"\n}\n";
        let off = round_trip(agent, ".github/copilot/settings.local.json", own);
        assert_eq!(off, own.replace("[\"mine\"]", "[\"mine\", \"note\"]"));
        round_trip(agent, ".github/copilot/settings.local.json", "{}\n");
    }
}

#[test]
fn antigravity_keeps_the_entries_of_a_mode() {
    let own = "{\n  \"entries\": [\n    {\n      \"path\": \"~/stack/one\"\n    }\n  ]\n}\n";
    let off = round_trip("antigravity", ".agents/skills.json", own);
    assert!(off.contains("~/stack/one") && off.contains("\"exclude\": [\n    \"note\"\n  ]"));
}

#[test]
fn opencode_keeps_comments_and_other_rules() {
    let own = "{\n  // mine\n  \"skills\": [\"~/stack/one\"],\n  \"permissions\": [\n    {\"action\": \"skill\", \"resource\": \"x\", \"effect\": \"deny\"}, // why\n  ],\n}\n";
    let off = round_trip("opencode", "opencode.jsonc", own);
    assert!(off.contains("// mine") && off.contains("// why") && off.contains("\"resource\":\"note\""));
    round_trip("opencode", "opencode.json", "{\n  \"model\": \"x\"\n}\n");
}

#[test]
fn opencode_allows_a_skill_that_a_wide_rule_denies() {
    let root = temp("allow");
    let skill = Skill { name: "note", path: &root };
    let wide = r#"{"permissions":[{"action":"skill","resource":"*","effect":"deny"}]}"#;
    let on = switch_skill("opencode", (&root, &root), wide, &skill, true).unwrap();
    assert!(on.contains(r#""effect":"allow""#));
    assert_eq!(switch_skill("opencode", (&root, &root), &on, &skill, false).unwrap(), wide);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn pi_takes_out_one_path() {
    let off = round_trip("pi", ".pi/settings.json", "{\n  \"skills\": [\n    \"~/stack/one\"\n  ]\n}\n");
    assert_eq!(off, "{\n  \"skills\": [\n    \"~/stack/one\",\n    \"-~/.agents/skills/note\"\n  ]\n}\n");
}

#[test]
fn cursor_grok_and_codex_say_why_a_skill_stays_on() {
    for (agent, name) in [("cursor", "Cursor"), ("grok", "Grok Build"), ("codex", "Codex")] {
        let error = find(agent).unwrap().set_skills(Path::new("/h"), Path::new("/p"), &["x"], false).unwrap_err();
        assert!(error.starts_with(name), "{error}");
    }
}

#[test]
fn opencode_and_pi_run_no_plugins() {
    for (agent, name) in [("opencode", "OpenCode"), ("pi", "Pi")] {
        let error = find(agent).unwrap().add(Path::new("/h"), "x@m").unwrap_err();
        assert!(error.starts_with(&format!("{name} does not run these plugins")), "{error}");
    }
}

#[test]
fn grok_lists_a_plugin_and_takes_it_out_again() {
    let file = Path::new("config.toml");
    let own = "# mine\n[skills]\ndisabled = [\"a\"]\n\n[plugins]\nenabled = [\n  \"own\", # keep\n]\n";
    let on = switch_grok(file, own, "tool", Some(true)).unwrap();
    assert!(on.contains("# mine") && on.contains("# keep") && on.contains("\"tool\""));
    assert_eq!(switch_grok(file, &on, "tool", None).unwrap(), own);
    let off = switch_grok(file, &on, "tool", Some(false)).unwrap();
    assert!(off.contains("disabled = [\"tool\"]"));
    assert_eq!(switch_grok(file, &off, "tool", None).unwrap(), own);
    assert_eq!(switch_grok(file, "", "tool", Some(true)).unwrap(), "[plugins]\nenabled = [\"tool\"]\n");
    assert!(switch_grok(file, "[plugins\n", "tool", Some(true)).is_err());
}

#[test]
fn a_project_setting_clears_only_its_own_entries() {
    let file = Path::new("config.toml");
    let own = "[plugins]\npaths = [\"~/mine\"]\n";
    let on = edit_lists::add(file, own, &["plugins", "paths"], json!("~/stack/tool")).unwrap();
    assert_eq!(on, "[plugins]\npaths = [\"~/mine\", \"~/stack/tool\"]\n");
    assert_eq!(clear_grok(file, &on, "tool", Some("~/stack/tool")).unwrap(), own);
    let file = Path::new("plugins.json");
    let own = "{\n  \"exclude\": [\"other\"]\n}\n";
    let off = edit_lists::add(file, own, &["exclude"], json!("tool")).unwrap();
    let on = edit_lists::add(file, &off, &["entries"], json!({"path":"~/stack/tool"})).unwrap();
    assert_eq!(clear_agy(file, &on, "tool", "~/stack/tool").unwrap(), own);
}

#[test]
fn a_list_edit_refuses_a_value_that_is_no_list() {
    let file = Path::new("settings.json");
    assert!(edit_lists::add(file, r#"{"skills":"x"}"#, &["skills"], json!("a")).is_err());
    assert!(edit_lists::add(file, "[]", &["skills"], json!("a")).is_err());
    let first = edit_lists::drop(file, r#"{"skills":["a","b","a"],"k":1}"#, &["skills"], |v| v == "a").unwrap();
    assert_eq!(first, r#"{"skills":["b"],"k":1}"#);
    assert_eq!(edit_lists::drop(file, &first, &["skills"], |v| v == "b").unwrap(), r#"{"k":1}"#);
}
