use super::*;

fn edit(file: &Path, table: &str, name: &str, key: &str, value: Option<Value>) -> Result<(), String> {
    if let Some(text) = toml_edit(file, table, name, key, value)? {
        fs::write(file, text).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[test]
fn reads_the_type_from_plugin_json_then_the_folder() {
    let dir = std::env::temp_dir().join(format!("whystack-type-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("roles/x")).unwrap();
    fs::create_dir_all(dir.join("mods/y/.claude-plugin")).unwrap();
    fs::create_dir_all(dir.join("tools/z")).unwrap();
    let typed = |t: &str| json!({ "extensions": { "com.whykothari.whystack": { "plugin-type": t } } }).to_string();
    fs::write(dir.join("roles/x/plugin.json"), typed("tool")).unwrap();
    fs::write(dir.join("mods/y/.claude-plugin/plugin.json"), typed("mod")).unwrap();
    fs::write(dir.join("tools/z/plugin.json"), typed("other")).unwrap();
    assert_eq!(plugin_type(&dir, &json!({ "source": "./roles/x" })), "tool");
    assert_eq!(plugin_type(&dir, &json!({ "source": { "path": "./mods/y" } })), "mod");
    assert_eq!(plugin_type(&dir, &json!({ "source": "./tools/z" })), "tool");
    assert_eq!(plugin_type(&dir, &json!({ "source": "./roles/none" })), "role");
    assert_eq!(plugin_type(&dir, &json!({ "source": "./other/w" })), "");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn sets_a_line_and_keeps_the_rest() {
    let text = "model = \"x\" # mine\n\n[plugins.\"a@m\"]\nenabled = true\n\n[other]\nk = 1\n";
    let off = set_line(text, "plugins.\"a@m\"", "enabled", Some("false"));
    assert_eq!(
        off,
        "model = \"x\" # mine\n\n[plugins.\"a@m\"]\nenabled = false\n\n[other]\nk = 1\n"
    );
    let new = set_line(text, "plugins.\"b@m\"", "enabled", Some("true"));
    assert!(new.starts_with(text.trim_end()));
    assert!(new.ends_with("\n\n[plugins.\"b@m\"]\nenabled = true\n"));
    let gone = set_line(text, "plugins.\"a@m\"", "enabled", None);
    assert_eq!(gone, "model = \"x\" # mine\n\n[other]\nk = 1\n");
    assert_eq!(
        set_line("", "p.\"a\"", "enabled", Some("true")),
        "[p.\"a\"]\nenabled = true\n"
    );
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
    assert_eq!(
        header_of("[projects.\"/a/b.c\"]"),
        Some(vec!["projects".to_string(), "/a/b.c".to_string()])
    );
    let text = "[mcp_servers.team] # mine\nurl = \"https://a.example\"\n";
    let off = set_line(text, "mcp_servers.\"team\"", "enabled", Some("false"));
    assert_eq!(
        off,
        "[mcp_servers.team] # mine\nenabled = false\nurl = \"https://a.example\"\n"
    );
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
    edit(
        &file,
        "projects",
        "/x/y",
        "trust_level",
        Some(json!("trusted")),
    )
    .unwrap();
    let text = fs::read_to_string(&file).unwrap();
    assert_eq!(
        text,
        "# top\n[plugins.\"a@m\"]\nenabled = false\n\n[projects.\"/x/y\"]\ntrust_level = \"trusted\"\n"
    );
    edit(&file, "plugins", "a@m", "enabled", None).unwrap();
    assert!(!fs::read_to_string(&file).unwrap().contains("a@m"));
    fs::write(
        &file,
        "[mcp_servers.figma]\nurl = \"https://f\"\nenabled_tools = [\"a\"]\n",
    )
    .unwrap();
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
    fs::write(
        home.join(".codex/config.toml"),
        "[plugins.\"gmail@openai-curated\"]\nenabled = false\n",
    )
    .unwrap();

    let gmail = skill_sources(&home, "gmail:gmail");
    assert_eq!(gmail.len(), 1);
    assert_eq!(gmail[0]["plugin"], "gmail@openai-curated");
    assert_eq!(gmail[0]["state"], "off");
    fs::create_dir_all(home.join(".codex/plugins/cache/openai-curated-remote/gmail/0.1.0"))
        .unwrap();
    assert_eq!(
        skill_sources(&home, "gmail:gmail")[1]["state"],
        "not installed"
    );
    let plans = skill_sources(&home, "writing-plans");
    assert_eq!(plans[0]["plugin"], "superpowers");
    assert_eq!(plans[0]["state"], "not installed");
    assert!(skill_sources(&home, "gone").is_empty());
    let _ = fs::remove_dir_all(&home);
}
