use super::*;

fn skill(home: &Path, folder: &str, name: &str, body: &str, plugin: Option<&str>) -> ComputerSkill {
    let path = home.join(folder).join(name);
    fs::create_dir_all(&path).unwrap();
    fs::write(path.join("SKILL.md"), format!("---\nname: {name}\ndescription: d\n---\n{body}\n")).unwrap();
    ComputerSkill { name: name.into(), plugin: plugin.map(String::from), path }
}

fn agent(id: &'static str, name: &'static str, skills: Vec<ComputerSkill>) -> Agent {
    (id, name, ComputerSkills { skills, plugins_read: true })
}

#[test]
fn a_card_shows_uses_and_other_copies() {
    let home = std::env::temp_dir().join(format!("whystack-look-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    let one = agent(
        "claude",
        "Claude Code",
        vec![
            skill(&home, ".claude/skills", "review", "new", None),
            skill(&home, ".claude/skills", "same", "x", None),
            skill(&home, "cache/market/tool/2.0/skills", "review", "z", Some("tool")),
        ],
    );
    let two = agent(
        "codex",
        "Codex",
        vec![skill(&home, ".codex/skills", "review", "old", None), skill(&home, ".codex/skills", "same", "x", None)],
    );
    let agents = [one, two];
    let copies = other_copies(&agents);
    assert_eq!(copies.len(), 2);
    assert_eq!(copies[&("claude", "review")], ["Codex"]);
    assert_eq!(copies[&("codex", "review")], ["Claude Code"]);

    let old = home.join("cache/market/tool/1.0/skills/review").display().to_string();
    let read = home.join(".codex/skills/same").display().to_string();
    let loads = |list: &[(&str, u64)]| AgentLoads {
        sessions: 1,
        skills: list.iter().map(|(k, n)| (k.to_string(), *n)).collect(),
    };
    let first = card(&agents[0], &copies, Some(&loads(&[("review", 2), ("tool:review", 3), (&old, 4)])));
    let rows: Vec<_> =
        first["skills"].as_array().unwrap().iter().map(|r| (&r["name"], &r["plugin"], &r["uses"])).collect();
    assert_eq!(json!(rows), json!([["same", null, 0], ["review", null, 2], ["review", "tool", 7]]));
    let second = card(&agents[1], &copies, Some(&loads(&[(&read, 5)])));
    assert_eq!(second["skills"][1]["uses"], 5);
    assert_eq!(card(&agents[1], &copies, None)["skills"][0]["uses"], Value::Null);
    let _ = fs::remove_dir_all(&home);
}
