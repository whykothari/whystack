use super::*;

fn edit(file: &Path, table: &str, name: &str, key: &str, value: Option<Value>) -> Result<(), String> {
    if let Some(text) = toml_edit(file, table, name, key, value)? {
        fs::write(file, text).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[test]
fn sets_a_line_and_keeps_the_rest() {
    let text = "model = \"x\" # mine\n\n[plugins.\"a@m\"]\nenabled = true\n\n[other]\nk = 1\n";
    let off = set_line(text, "plugins.\"a@m\"", "enabled", Some("false"));
    assert_eq!(off, "model = \"x\" # mine\n\n[plugins.\"a@m\"]\nenabled = false\n\n[other]\nk = 1\n");
    let new = set_line(text, "plugins.\"b@m\"", "enabled", Some("true"));
    assert!(new.starts_with(text.trim_end()));
    assert!(new.ends_with("\n\n[plugins.\"b@m\"]\nenabled = true\n"));
    let gone = set_line(text, "plugins.\"a@m\"", "enabled", None);
    assert_eq!(gone, "model = \"x\" # mine\n\n[other]\nk = 1\n");
    assert_eq!(set_line("", "p.\"a\"", "enabled", Some("true")), "[p.\"a\"]\nenabled = true\n");
    let long = set_line("[t]\nenabled_x = 1\n", "t", "enabled", Some("true"));
    assert_eq!(long, "[t]\nenabled = true\nenabled_x = 1\n");
}

#[test]
fn finds_a_header_in_any_form() {
    let want = Some(vec!["mcp_servers".to_string(), "team".to_string()]);
    for line in [
        "[mcp_servers.team]",
        "[mcp_servers.team] # mine",
        "  [ mcp_servers . team ]  ",
        "[mcp_servers.\"team\"]",
        "['mcp_servers'.'team']#x",
    ] {
        assert_eq!(header_of(line), want, "{line}");
    }
    assert_eq!(header_of("[[mcp_servers.team]]"), None);
    assert_eq!(header_of("[mcp_servers.team] x = 1"), None);
    assert_eq!(header_of("[projects.\"/a/b.c\"]"), Some(vec!["projects".to_string(), "/a/b.c".to_string()]));
    let text = "[mcp_servers.team] # mine\nurl = \"https://a.example\"\n";
    let off = set_line(text, "mcp_servers.\"team\"", "enabled", Some("false"));
    assert_eq!(off, "[mcp_servers.team] # mine\nenabled = false\nurl = \"https://a.example\"\n");
}

#[test]
fn refuses_a_file_that_it_cannot_read() {
    let dir = std::env::temp_dir().join(format!("whystack-read-{}", std::process::id()));
    let _ = fs::create_dir_all(&dir);
    let file = dir.join("config.toml");
    assert_eq!(read_config(&file).unwrap(), "");
    fs::write(&file, b"a = \"\xff\"\n").unwrap();
    assert!(edit(&file, "t", "x", "enabled", Some(json!(true))).is_err());
    assert_eq!(fs::read(&file).unwrap(), b"a = \"\xff\"\n");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn refuses_a_key_that_needs_escapes() {
    assert!(quoted("a\"b").is_err());
    assert_eq!(quoted("figma@whystack").unwrap(), "\"figma@whystack\"");
}

#[test]
fn edits_a_toml_file() {
    let dir = std::env::temp_dir().join(format!("whystack-plugins-{}", std::process::id()));
    let _ = fs::create_dir_all(&dir);
    let file = dir.join("config.toml");
    fs::write(&file, "# top\n[plugins.\"a@m\"]\nenabled = true\n").unwrap();
    edit(&file, "plugins", "a@m", "enabled", Some(json!(false))).unwrap();
    edit(&file, "projects", "/x/y", "trust_level", Some(json!("trusted"))).unwrap();
    let text = fs::read_to_string(&file).unwrap();
    assert_eq!(text, "# top\n[plugins.\"a@m\"]\nenabled = false\n\n[projects.\"/x/y\"]\ntrust_level = \"trusted\"\n");
    edit(&file, "plugins", "a@m", "enabled", None).unwrap();
    assert!(!fs::read_to_string(&file).unwrap().contains("a@m"));
    fs::write(&file, "[mcp_servers.figma]\nurl = \"https://f\"\nenabled_tools = [\"a\"]\n").unwrap();
    edit(&file, "mcp_servers", "figma", "enabled", Some(json!(false))).unwrap();
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.starts_with("[mcp_servers.figma]\nenabled = false\n"));
    assert!(text.contains("enabled_tools"));
    edit(&file, "mcp_servers", "figma", "enabled", None).unwrap();
    assert!(!fs::read_to_string(&file).unwrap().contains("enabled ="));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn finds_where_an_outside_skill_comes_from() {
    let home = std::env::temp_dir().join(format!("whystack-sources-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    let skill = |dir: &str| {
        fs::create_dir_all(home.join(dir)).unwrap();
        fs::write(home.join(dir).join("SKILL.md"), "x").unwrap();
    };
    skill(".codex/plugins/cache/openai-curated/gmail/1.0.0/skills/gmail");
    skill(".codex/.tmp/plugins/plugins/superpowers/skills/writing-plans");
    fs::write(home.join(".codex/config.toml"), "[plugins.\"gmail@openai-curated\"]\nenabled = false\n").unwrap();

    let gmail = skill_sources(&home, "gmail:gmail");
    assert_eq!(gmail.len(), 1);
    assert_eq!(gmail[0]["plugin"], "gmail@openai-curated");
    assert_eq!(gmail[0]["state"], "off");
    fs::create_dir_all(home.join(".codex/plugins/cache/openai-curated-remote/gmail/0.1.0")).unwrap();
    assert_eq!(skill_sources(&home, "gmail:gmail")[1]["state"], "not installed");
    let plans = skill_sources(&home, "writing-plans");
    assert_eq!(plans[0]["plugin"], "superpowers");
    assert_eq!(plans[0]["state"], "not installed");
    assert!(skill_sources(&home, "gone").is_empty());
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn reads_a_tool_from_a_plugin_folder() {
    let home = std::env::temp_dir().join(format!("whystack-other-{}", std::process::id()));
    fs::create_dir_all(home.join(".cursor/plugins/local/apify")).unwrap();
    let m = Market { name: "m".into(), tools: vec!["apify".into(), "figma".into()], dirs: Default::default() };
    let cursor = read_agent("cursor", &home, &m, &home);
    assert!(cursor.added.contains("apify@m") && !cursor.added.contains("figma@m"));
    assert_eq!(cursor.every.get("apify@m"), Some(&json!(true)));
    assert!(read_agent("grok", &home, &m, &home).added.is_empty());
    assert!(!has_project("cursor") && has_project("codex"));
    assert_eq!(project_note("antigravity").as_deref(), Some("No per-project plugins in Antigravity"));
    fs::remove_dir_all(&home).unwrap();
}

fn skill(dir: &Path) {
    fs::create_dir_all(dir).unwrap();
    fs::write(dir.join("SKILL.md"), "").unwrap();
}

#[test]
fn lists_the_skills_that_load_in_a_project() {
    let base = std::env::temp_dir().join(format!("whystack-project-skills-{}", std::process::id()));
    let (home, dir, core) = (base.join("home"), base.join("p"), base.join("stack/core-skill"));
    let user = home.join(".claude/skills");
    skill(&core);
    skill(&user.join("mine"));
    skill(&user.join("hidden"));
    skill(&user.join("synced/account/docs"));
    skill(&dir.join(".claude/skills/local"));
    skill(&dir.join(".claude/skills/mine"));
    skill(&base.join("tool/skills/draw"));
    skill(&base.join("tool/extra"));
    skill(&base.join("off/skills/never"));
    std::os::unix::fs::symlink(&core, user.join("core-skill")).unwrap();
    fs::create_dir_all(base.join("tool/.claude-plugin")).unwrap();
    fs::write(base.join("tool/.claude-plugin/plugin.json"), r#"{"skills":["./extra"]}"#).unwrap();
    fs::write(
        dir.join(".claude/settings.local.json"),
        r#"{"skillOverrides":{"hidden":"off","docs":"off"},"enabledPlugins":{"stopped@m":false}}"#,
    )
    .unwrap();
    fs::write(
        home.join(".claude/settings.json"),
        r#"{"skillOverrides":{"mine2":"off"},"enabledPlugins":{"stopped@m":true}}"#,
    )
    .unwrap();
    skill(&user.join("mine2"));
    skill(&base.join("stopped/skills/paused"));

    let places = Places { home, dir, core: HashSet::from([core.canonicalize().unwrap()]) };
    let claude = claude_skills(
        &places,
        &json!([
            { "id": "tool@m", "enabled": true, "readFromFolder": base.join("tool"), "installPath": base.join("old") },
            { "id": "off@m", "enabled": false, "installPath": base.join("off") },
            { "id": "stopped@m", "enabled": false, "installPath": base.join("stopped") },
            { "id": "shadowed@synced", "enabled": true, "installPath": "" },
        ]),
    );
    let codex = codex_skills(
        &places,
        &json!({ "result": { "data": [{ "skills": [
            { "name": "core-skill", "path": core.join("SKILL.md"), "scope": "user", "enabled": true },
            { "name": "gone", "path": "/x/gone/SKILL.md", "scope": "user", "enabled": false },
            { "name": "tool:draw", "path": "/x/draw/SKILL.md", "scope": "user", "enabled": true, "pluginId": "tool@m" },
            { "name": "imagegen", "path": "/x/imagegen/SKILL.md", "scope": "system", "enabled": true },
        ] }] } }),
    );
    let rows: Vec<Value> = groups(&[("claude", claude), ("codex", codex)])
        .iter()
        .flat_map(|g| {
            g["skills"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| json!([g["kind"], g["plugin"], s["name"], s["agents"], s["off"]]))
        })
        .collect();
    assert_eq!(
        json!(rows),
        json!([
            ["core", null, "core-skill", ["claude", "codex"], []],
            ["project", null, "local", ["claude"], []],
            ["computer", null, "hidden", ["claude"], ["claude"]],
            ["computer", null, "mine", ["claude"], []],
            ["account", null, "docs", ["claude"], []],
            ["plugin", "stopped@m", "paused", ["claude"], ["claude"]],
            ["plugin", "tool@m", "draw", ["claude", "codex"], []],
            ["plugin", "tool@m", "extra", ["claude"], []],
            ["built-in", null, "imagegen", ["codex"], []],
        ])
    );
    fs::remove_dir_all(base).unwrap();
}
