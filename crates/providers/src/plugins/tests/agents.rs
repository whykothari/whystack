use super::*;

struct Temp(PathBuf);

impl Temp {
    fn new(name: &str) -> Temp {
        let dir = std::env::temp_dir().join(format!("whystack-agent-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Temp(dir.canonicalize().unwrap())
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn skill(&self, path: &str) {
        let name = path.rsplit('/').next().unwrap();
        self.write(&format!("{path}/SKILL.md"), &format!("---\nname: {name}\n---\n"));
    }

    fn places(&self) -> Places {
        Places { home: self.0.join("home"), dir: self.0.join("p"), core: HashSet::new() }
    }

    fn skills(&self, agent: &str, plugins: Vec<Plugin>) -> Vec<String> {
        let places = self.places();
        let plugins = native_plugins(agent, &places.home, &places.dir, plugins);
        let read = native_skills(agent, &places, plugins);
        let mut rows: Vec<String> = read
            .skills
            .iter()
            .map(|s| {
                let place = s.path.strip_prefix(&self.0).unwrap().parent().unwrap().display().to_string();
                format!("{} {place}{}", s.name, if s.on { "" } else { " off" })
            })
            .collect();
        rows.sort();
        rows
    }

    fn plugin(&self, id: &str, on: bool) -> Plugin {
        self.write("tool/plugin.json", r#"{"name":"tool"}"#);
        self.skill("tool/skills/draw");
        Plugin { id: id.into(), path: self.0.join("tool"), on }
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn copilot_reads_its_folders_and_both_settings_files() {
    let t = Temp::new("copilot");
    for skill in ["p/.github/skills/a", "p/.agents/skills/a", "home/.copilot/skills/b", "home/.agents/skills/gone"] {
        t.skill(skill);
    }
    t.skill("home/.claude/skills/not-read");
    t.write("home/.copilot/settings.json", r#"{"disabledSkills":["Gone"]}"#);
    t.write("p/.github/copilot/settings.json", r#"{"disabledSkills":["b"]}"#);
    t.write("p/.github/copilot/settings.local.json", r#"{"enabledPlugins":{"tool@m":true}}"#);
    let rows = ["a p/.github/skills", "b home/.copilot/skills off", "draw tool/skills"];
    for agent in ["copilot", "vscode"] {
        assert_eq!(t.skills(agent, vec![t.plugin("tool@m", false)]), rows);
    }
    t.write("p/.github/copilot/settings.local.json", r#"{"disabledSkills":["tool:draw"]}"#);
    assert_eq!(t.skills("copilot", vec![t.plugin("tool@m", true)])[2], "draw tool/skills off");
}

#[test]
fn antigravity_reads_the_entries_and_the_exclude_list() {
    let t = Temp::new("agy");
    for skill in ["p/.agents/skills/a", "home/.gemini/config/skills/a", "home/.gemini/config/skills/b", "home/more/c"] {
        t.skill(skill);
    }
    t.write("p/.agents/skills.json", r#"{"entries":[{"path":"~/more","exclude":["x"]}],"exclude":["b"]}"#);
    let rows = ["a p/.agents/skills", "b home/.gemini/config/skills off", "c home/more", "draw tool/skills"];
    assert_eq!(t.skills("antigravity", vec![t.plugin("tool", true)]), rows);
    t.write("p/.agents/plugins.json", r#"{"exclude":["tool"]}"#);
    assert_eq!(t.skills("antigravity", vec![t.plugin("tool", true)])[3], "draw tool/skills off");
    let places = t.places();
    assert_eq!(agy_project(&places.home, &places.dir, "tool"), json!(false));
    t.write("p/.agents/plugins.json", &json!({"entries":[{"path":t.0.join("tool")}]}).to_string());
    assert_eq!(agy_project(&places.home, &places.dir, "tool"), json!(true));
    assert_eq!(t.skills("antigravity", vec![])[3], "draw tool/skills");
}

#[test]
fn cursor_reads_every_folder_and_has_no_switch() {
    let t = Temp::new("cursor");
    for skill in ["p/.cursor/skills/a", "p/.codex/skills/b", "home/.cursor/plugins/local/tool/skills/c"] {
        t.skill(skill);
    }
    assert_eq!(
        t.skills("cursor", vec![]),
        ["a p/.cursor/skills", "b p/.codex/skills", "c home/.cursor/plugins/local/tool/skills"]
    );
    assert!(skill_note("cursor").is_some() && !has_project("cursor"));
}

#[test]
fn grok_needs_trust_and_an_enabled_plugin() {
    let t = Temp::new("grok");
    for skill in ["p/.grok/skills/a", "p/.agents/skills/a", "home/.grok/skills/b", "home/.grok/skills/gone"] {
        t.skill(skill);
    }
    t.skill("home/.grok/plugins/copy/skills/c");
    t.plugin("tool", true);
    t.write("home/.grok/config.toml", "[skills]\ndisabled = [\"gone\"]\n");
    t.write("p/.grok/config.toml", "[plugins]\npaths = [\"../../tool\", \"../tool\"]\n");
    assert_eq!(t.skills("grok", vec![]), ["b home/.grok/skills"]);
    let Places { home, dir, .. } = t.places();
    assert!(!grok_can_enable(&home, &dir, "tool"));
    t.write("home/.grok/trusted_folders.toml", &format!("[folders.\"{}\"]\ntrusted = true\n", dir.display()));
    assert!(grok_can_enable(&home, &dir, "tool") && !grok_can_enable(&home, &dir, "copy"));
    assert_eq!(grok_project(&home, &dir, "tool"), json!(true));
    let shown: Vec<_> = t.skills("grok", vec![]);
    assert_eq!(shown.len(), 3, "{shown:?}");
    assert_eq!(shown[0], "a p/.grok/skills");
    t.write("home/.grok/config.toml", "[plugins]\nenabled = [\"copy\"]\n");
    assert!(grok_plugins(&home, None)[0].on);
    t.write("p/.grok/config.toml", "[plugins]\ndisabled = [\"copy\"]\n");
    assert_eq!(grok_project(&home, &dir, "copy"), json!(false));
    assert_eq!(plugin_on("grok", &home, &dir, "copy@m"), Ok(false));
    assert!(grok_can_enable(&home, &dir, "copy"));
}

#[test]
fn grok_finds_a_plugin_of_claude_before_a_project_path() {
    let t = Temp::new("grok-claude");
    let tool = t.plugin("tool", false).path;
    let installed = json!({"plugins":{"tool@m":[{"scope":"user","installPath":tool}]}});
    t.write("home/.claude/plugins/installed_plugins.json", &installed.to_string());
    t.write("home/.claude/settings.json", r#"{"enabledPlugins":{"tool@m":false}}"#);
    let Places { home, dir, .. } = t.places();
    t.write("home/.grok/trusted_folders.toml", &format!("[folders.\"{}\"]\ntrusted = true\n", dir.display()));
    t.write("p/.grok/config.toml", &format!("[plugins]\npaths = [\"{}\"]\n", tool.display()));
    assert_eq!(plugin_on("grok", &home, &dir, "tool@m"), Ok(false));
    assert!(!grok_can_enable(&home, &dir, "tool"));
}

#[test]
fn opencode_reads_the_folder_list_and_the_last_rule() {
    let t = Temp::new("opencode");
    for skill in ["p/.opencode/skills/a", "home/.claude/skills/b", "home/stack/c"] {
        t.skill(skill);
    }
    let rules = "// mine\n{\"skills\": [\"~/stack/c\"], \"permissions\": [\n{\"action\":\"skill\",\"resource\":\"*\",\"effect\":\"allow\"},\n{\"action\":\"skill\",\"resource\":\"b*\",\"effect\":\"deny\"},]}";
    t.write("p/opencode.jsonc", rules);
    assert_eq!(t.skills("opencode", vec![]), ["a p/.opencode/skills", "b home/.claude/skills off", "c home/stack"]);
}

#[test]
fn pi_reads_the_project_list_only_with_trust() {
    let t = Temp::new("pi");
    for skill in ["p/.pi/skills/a", "home/.pi/agent/skills/b", "home/stack/c"] {
        t.skill(skill);
    }
    t.write("p/.pi/settings.json", r#"{"skills":["~/stack/c","-~/.pi/agent/skills/b"]}"#);
    assert_eq!(t.skills("pi", vec![]), ["b home/.pi/agent/skills"]);
    t.write("home/.pi/agent/trust.json", &json!({ t.0.join("p").to_str().unwrap(): true }).to_string());
    assert_eq!(t.skills("pi", vec![]), ["a p/.pi/skills", "b home/.pi/agent/skills off", "c home/stack"]);
}

#[test]
fn the_home_page_reads_the_real_switch_of_each_agent() {
    let t = Temp::new("home");
    t.skill("home/.agents/skills/note");
    t.write("home/.copilot/settings.json", r#"{"disabledSkills":["note"]}"#);
    t.write("home/.grok/config.toml", "[skills]\ndisabled = [\"note\"]\n");
    t.write("home/.gemini/config/skills.json", r#"{"exclude":["note"]}"#);
    t.write("home/.pi/agent/settings.json", r#"{"skills":["-~/.agents/skills/note"]}"#);
    let rule = r#"{"permissions":[{"action":"skill","resource":"note","effect":"deny"}]}"#;
    t.write("home/.config/opencode/opencode.json", rule);
    for (agent, on) in [
        ("copilot", false),
        ("grok", false),
        ("antigravity", false),
        ("pi", false),
        ("opencode", false),
        ("cursor", true),
    ] {
        let list = home_skills(agent, &t.0.join("home"));
        assert_eq!(list.iter().map(|(n, _, on)| (n.as_str(), *on)).collect::<Vec<_>>(), [("note", on)], "{agent}");
    }
}

#[test]
fn a_cli_list_gives_the_state_and_the_folder() {
    let home = Path::new("/h");
    let live = json!({"name":"one","enabled":false,"source":"live","marketplace":"mk","rootPath":"/m/one"});
    let live = cli_plugin(&live, home).unwrap();
    assert_eq!((live.id.as_str(), live.on, live.path), ("one@mk", false, PathBuf::from("/m/one")));
    let direct = json!({"name":"one","enabled":true,"marketplace":""});
    let direct = cli_plugin(&direct, home).unwrap();
    assert_eq!((direct.id.as_str(), direct.on), ("one", true));
    assert!(cli_plugin(&json!({"name":"one"}), home).is_none());
}

#[test]
fn one_unreadable_entry_does_not_hide_the_others() {
    let read = |items: Value| {
        let (list, unreadable) = split_plugins(items.as_array().unwrap(), Path::new("/h"))?;
        Some((list.into_iter().map(|p| p.id).collect::<Vec<_>>(), unreadable))
    };
    let strange = json!({"name":"strange"});
    let builtin = json!({"name":"core","enabled":true,"source":"builtin"});
    let good = json!({"name":"one","enabled":true});
    assert_eq!(read(json!([strange, good, builtin])), Some((vec!["one".to_string()], vec!["strange".to_string()])));
    assert_eq!(read(json!([good, {"enabled":"yes"}])), Some((vec!["one".to_string()], vec![String::new()])));
    assert_eq!(read(json!([strange, builtin])), None);
    assert_eq!(read(json!([builtin])), Some((vec![], vec![])));
    assert_eq!(read(json!([])), Some((vec![], vec![])));
}

#[test]
fn an_unreadable_entry_can_be_a_tool_that_the_list_lacks() {
    let m = Market { name: "mk".into(), tools: vec!["one".into(), "two".into()], dirs: Default::default() };
    let state = |names: &[&str]| Agent {
        added: ["one@mk".to_string()].into(),
        unreadable: names.iter().map(|n| n.to_string()).collect(),
        ..Agent::default()
    };
    assert!(state(&["two"]).may_have("two", &m));
    assert!(state(&["two@mk"]).may_have("two", &m));
    assert!(state(&[""]).may_have("two", &m));
    assert!(!state(&["other"]).may_have("two", &m));
    assert!(!state(&["one", ""]).may_have("one", &m));
}
