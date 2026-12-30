use super::*;
use crate::device::{Link, Restore};

const RULES: &str = "agents/AGENTS.md";
const OFF: &str = "[skills]\noff = [\"noisy\"]\n";
const LISTS: [(&str, &str, &str, &str); 5] = [
    (
        "copilot",
        ".copilot/settings.json",
        "{\n    \"model\": \"x\",\n    \"disabledSkills\": [\"mine\"]\n}",
        "/disabledSkills",
    ),
    (
        "antigravity",
        ".gemini/config/skills.json",
        "{\"entries\":[{\"path\":\"~/x\"}],\"exclude\":[\"mine\"]}\n",
        "/exclude",
    ),
    (
        "grok",
        ".grok/config.toml",
        "# top\n[skills]\ndisabled = ['mine'] # why\npaths = [\"~/x\"]\n",
        "/skills/disabled",
    ),
    (
        "opencode",
        ".config/opencode/opencode.jsonc",
        "{\n  // my rule\n  \"permissions\": [\n    {\"action\":\"skill\",\"resource\":\"mine\",\"effect\":\"deny\"}, // keep\n  ],\n}\n",
        "/permissions",
    ),
    ("pi", ".pi/agent/settings.json", "{\"skills\": [\"~/x\"]}", "/skills"),
];

struct Home(PathBuf);

impl Home {
    fn new(name: &str, stack: &str) -> Home {
        let dir = std::env::temp_dir().join(format!("whystack-link-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let home = Home(dir);
        home.put(&format!("stack/{RULES}"), "rules");
        home.put("stack/agents/stack.toml", stack);
        home
    }

    fn at(&self, file: &str) -> PathBuf {
        self.0.join(file)
    }

    fn put(&self, file: &str, text: &str) {
        fs::create_dir_all(self.at(file).parent().unwrap()).unwrap();
        fs::write(self.at(file), text).unwrap();
    }

    fn text(&self, file: &str) -> String {
        fs::read_to_string(self.at(file)).unwrap()
    }

    fn list(&self, file: &str, at: &str) -> Vec<Value> {
        let doc = list_text::read(&self.at(file), &self.text(file)).unwrap();
        doc.pointer(at).and_then(Value::as_array).cloned().unwrap_or_default()
    }

    fn connect(&self, ids: &[&str]) {
        self.put("state/connected.json", &json!({ "connected": ids, "seen": ids }).to_string());
    }

    fn env(&self) -> Env {
        Env {
            home: self.0.clone(),
            stack: whystack_stack::Stack::load(&self.at("stack")).unwrap(),
            state: self.at("state"),
            workspaces: Vec::new(),
            added: Vec::new(),
            bin: None,
        }
    }

    fn job(&self, job: &impl Job) -> String {
        let done = apply_with(self.env(), job, None);
        assert!(done.ok, "{}", lines(&done.out));
        lines(&done.out)
    }

    fn link(&self) -> String {
        self.job(&Link { dry: false })
    }

    fn undo(&self) -> String {
        lines(&crate::undo(self.env(), Path::new("")).unwrap())
    }

    fn linked(&self, file: &str) -> bool {
        fs::read_link(self.at(file)).is_ok_and(|t| t == self.at("stack").join(RULES))
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn links_the_rules_only_for_connected_agents_and_keeps_old_links() {
    let home = Home::new("rules", "");
    let all = [
        ("antigravity", ".gemini/AGENTS.md"),
        ("copilot", ".copilot/copilot-instructions.md"),
        ("grok", ".grok/AGENTS.md"),
        ("opencode", ".config/opencode/AGENTS.md"),
        ("pi", ".pi/agent/AGENTS.md"),
    ];
    home.connect(&["pi"]);
    home.link();
    assert!(home.linked(".agents/AGENTS.md") && home.linked(all[4].1));
    assert!(all[..4].iter().all(|(_, file)| !home.at(file).exists()));
    home.connect(&all.map(|(id, _)| id));
    home.link();
    assert!(all.iter().all(|(_, file)| home.linked(file)));
    home.connect(&[]);
    home.link();
    assert!(all.iter().all(|(_, file)| home.linked(file)));
    home.job(&Restore::default());
    assert!(all.iter().all(|(_, file)| fs::symlink_metadata(home.at(file)).is_err()));
}

#[test]
fn one_link_serves_two_agents_that_share_a_file() {
    let home = Home::new("shared", "[copilot]\nskills.off = [\"a\"]\n[vscode]\nskills.off = [\"b\"]\n");
    let (rules, settings) = (".copilot/copilot-instructions.md", ".copilot/settings.json");
    home.connect(&["vscode"]);
    home.link();
    assert!(home.linked(rules));
    assert_eq!(home.list(settings, "/disabledSkills"), ["b"]);
    home.connect(&["copilot", "vscode"]);
    let pair = home.at("stack").join(RULES);
    let same = links::destinations(&home.at("stack"), &home.0);
    assert_eq!(same.iter().filter(|p| **p == (pair.clone(), home.at(rules))).count(), 1);
    home.link();
    assert_eq!(home.list(settings, "/disabledSkills"), ["a", "b"]);
    home.connect(&["copilot"]);
    home.link();
    assert!(home.linked(rules));
    assert_eq!(home.list(settings, "/disabledSkills"), ["a"]);
    home.job(&Restore::default());
    assert!(!home.at(settings).exists());
}

#[test]
fn moves_a_file_of_the_user_to_the_backup_and_undo_puts_it_back() {
    let home = Home::new("existing", "");
    let file = ".gemini/AGENTS.md";
    home.put(file, "mine");
    home.connect(&["antigravity"]);
    assert!(home.link().contains("moved"));
    assert!(home.linked(file));
    home.undo();
    assert_eq!(home.text(file), "mine");
    assert!(!home.at(".agents/AGENTS.md").exists());
}

#[test]
fn adds_to_each_list_and_takes_out_only_its_own_entries() {
    for undo in [true, false] {
        let home = Home::new(&format!("lists-{undo}"), OFF);
        for (_, file, text, _) in LISTS {
            home.put(file, text);
        }
        home.connect(&LISTS.map(|l| l.0));
        home.link();
        for (id, file, _, at) in LISTS {
            let list = home.list(file, at);
            assert!(list.len() == 2 && list[1].to_string().contains("noisy"), "{id}: {list:?}");
        }
        assert!(home.text(LISTS[2].1).contains("# why") && home.text(LISTS[3].1).contains("// keep"));
        let once = LISTS.map(|l| home.text(l.1));
        home.link();
        assert_eq!(once, LISTS.map(|l| home.text(l.1)));
        if undo {
            home.put("stack/agents/stack.toml", "");
            home.link();
            home.undo();
            assert_eq!(once, LISTS.map(|l| home.text(l.1)));
        }
        home.job(&Restore::default());
        for (id, file, text, _) in LISTS {
            assert_eq!(home.text(file), text, "{id}");
        }
        assert!(!home.at("state/linked-skills.json").exists());
    }
}

#[test]
fn makes_a_missing_list_and_takes_it_away_again() {
    for (id, file, _, at) in LISTS {
        let toml = file.ends_with("toml");
        let texts =
            if toml { ["[ui]\na = 1\n", "[skills]\n# mine\npaths = []\n"] } else { ["{}", "{\n  \"a\": 1\n}\n"] };
        for text in [None, Some(texts[0]), Some(texts[1])] {
            let home = Home::new(&format!("missing-{id}"), OFF);
            let file = if id == "opencode" { ".config/opencode/opencode.json" } else { file };
            if let Some(text) = text {
                home.put(file, text);
            }
            home.connect(&[id]);
            home.link();
            assert_eq!(home.list(file, at).len(), 1, "{id}");
            home.undo();
            assert_eq!(fs::read_to_string(home.at(file)).ok().as_deref(), text, "{id} undo");
            home.link();
            home.job(&Restore::default());
            assert_eq!(fs::read_to_string(home.at(file)).ok().as_deref(), text, "{id} unlink");
        }
    }
}

#[test]
fn undo_keeps_what_the_user_added_later() {
    let home = Home::new("later", OFF);
    let file = ".copilot/settings.json";
    home.connect(&["copilot"]);
    home.link();
    home.put(file, r#"{"disabledSkills":["noisy","later"],"model":"x"}"#);
    home.undo();
    assert_eq!(home.text(file), r#"{"disabledSkills":["later"],"model":"x"}"#);
}

#[test]
fn a_file_that_does_not_parse_stays_and_the_other_agents_go_on() {
    let home = Home::new("broken", OFF);
    home.put(".pi/agent/settings.json", "{ broken");
    home.connect(&["pi", "copilot"]);
    assert!(home.link().contains("not a valid settings file"));
    assert_eq!(home.text(".pi/agent/settings.json"), "{ broken");
    assert_eq!(home.list(".copilot/settings.json", "/disabledSkills"), ["noisy"]);
}

#[test]
fn an_allow_rule_after_the_deny_rule_gets_a_new_deny_rule() {
    let home = Home::new("order", OFF);
    let file = ".config/opencode/opencode.json";
    home.put(file, r#"{"permissions":[{"action":"skill","resource":"noisy","effect":"deny"},{"action":"skill","resource":"*","effect":"allow"}]}"#);
    home.connect(&["opencode"]);
    home.link();
    let list = home.list(file, "/permissions");
    assert!(list.len() == 3 && list[2]["effect"] == "deny");
}

#[test]
fn says_that_cursor_cannot_turn_off_a_skill() {
    let home = Home::new("cursor", OFF);
    home.connect(&["cursor"]);
    assert!(home.link().contains("Cursor has no file setting"));
    home.put("stack/agents/stack.toml", "");
    assert!(!home.link().contains("Cursor"));
}

#[test]
fn a_dry_run_names_each_link_and_list_and_writes_nothing() {
    let home = Home::new("dry", OFF);
    home.connect(&["grok"]);
    let said = home.job(&Link { dry: true });
    assert!(said.contains(".grok/AGENTS.md") && said.contains("would update skills.disabled"), "{said}");
    assert!(!home.at(".grok").exists() && !home.at(".agents").exists());
}
