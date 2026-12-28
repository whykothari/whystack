use super::*;
use crate::mode::tests::{env, scratch};
use std::path::PathBuf;
use whystack_providers::agents::connected_agents::FILE;
use whystack_stack::stack_files::read_json;

fn setup(name: &str, agents: &[&str]) -> (PathBuf, PathBuf) {
    let root = scratch(name);
    let role = root.join("stack/roles/team/demo");
    let skill = root.join("stack/plugins/tools/skills/greet");
    for folder in [&role, &skill, &root.join("state")] {
        fs::create_dir_all(folder).unwrap();
    }
    let market = root.join("stack/.claude-plugin/marketplace.json");
    fs::create_dir_all(market.parent().unwrap()).unwrap();
    let tools = json!({"name":"tools","source":"./plugins/tools"});
    fs::write(market, json!({"name":"own","plugins":[tools]}).to_string()).unwrap();
    fs::write(role.join("demo.toml"), "inherit = ['tools']\n").unwrap();
    fs::write(skill.join("SKILL.md"), "---\nname: greet\ndescription: Say hello.\n---\nHello.\n").unwrap();
    fs::write(root.join("state").join(FILE), json!({"connected":agents,"seen":agents}).to_string()).unwrap();
    let dir = root.join("p");
    (root, dir)
}

fn pick(root: &Path, name: &str) -> String {
    let dir = root.join("p");
    let mut env = env(root);
    env.added.push(dir.clone());
    let result = apply_with(env, &ModeAsk { dir, name: Some(name.into()), yes: true, ..Default::default() }, None);
    assert!(result.ok, "{:?}", result.out);
    format!("{:?}", result.out)
}

#[test]
fn links_role_skills_and_takes_them_out() {
    for (agent, folder) in [
        ("copilot", ".github/skills"),
        ("vscode", ".github/skills"),
        ("cursor", ".cursor/skills"),
        ("grok", ".grok/skills"),
    ] {
        let (root, dir) = setup(&format!("links-{agent}"), &[agent]);
        let link = dir.join(folder).join("greet");
        pick(&root, "demo");
        assert_eq!(fs::read_link(&link).unwrap(), root.join("stack/plugins/tools/skills/greet"), "{agent}");
        pick(&root, "demo");
        assert!(link.join("SKILL.md").is_file(), "{agent}");
        pick(&root, "none");
        assert!(absent(&link) && absent(&dir.join(folder)), "{agent}");
        fs::remove_dir_all(root).unwrap();
    }
}

#[test]
fn keeps_a_skill_folder_and_a_changed_link() {
    let (root, dir) = setup("links-own", &["cursor"]);
    let own = dir.join(".cursor/skills/greet");
    fs::create_dir_all(&own).unwrap();
    fs::write(own.join("SKILL.md"), "mine").unwrap();
    assert!(pick(&root, "demo").contains("keeps its own greet"));
    pick(&root, "none");
    assert_eq!(fs::read_to_string(own.join("SKILL.md")).unwrap(), "mine");
    fs::remove_dir_all(&own).unwrap();
    pick(&root, "demo");
    fs::remove_file(&own).unwrap();
    std::os::unix::fs::symlink(&root, &own).unwrap();
    pick(&root, "none");
    assert_eq!(fs::read_link(&own).unwrap(), root);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn lists_role_skills_beside_the_users_own() {
    for (agent, rel, key) in [
        ("opencode", "opencode.json", "skills"),
        ("pi", ".pi/settings.json", "skills"),
        ("antigravity", ".agents/skills.json", "entries"),
    ] {
        let (root, dir) = setup(&format!("lists-{agent}"), &[agent]);
        let file = dir.join(rel);
        let path = json!(root.join("stack/plugins/tools/skills/greet"));
        let item = |v: Value| if key == "entries" { json!({"path":v}) } else { v };
        pick(&root, "demo");
        assert_eq!(read_json(&file).unwrap()[key], json!([item(path.clone())]), "{agent}");
        pick(&root, "none");
        assert!(!file.exists(), "{agent}");

        fs::create_dir_all(file.parent().unwrap()).unwrap();
        let mine = json!({"other":true, key:[item(json!("./mine"))]});
        fs::write(&file, mine.to_string()).unwrap();
        pick(&root, "demo");
        let mut data = read_json(&file).unwrap();
        assert_eq!(data[key], json!([item(json!("./mine")), item(path)]), "{agent}");
        data[key].as_array_mut().unwrap().push(item(json!("./later")));
        fs::write(&file, data.to_string()).unwrap();
        pick(&root, "none");
        let after = read_json(&file).unwrap();
        assert_eq!(after, json!({"other":true, key:[item(json!("./mine")), item(json!("./later"))]}), "{agent}");
        fs::remove_dir_all(root).unwrap();
    }
}

#[test]
fn writes_skills_and_servers_in_one_file() {
    let (root, dir) = setup("lists-both", &["opencode", "pi"]);
    fs::write(
        root.join("stack/plugins/tools/mcp.json"),
        json!({"mcpServers":{"one":{"type":"stdio","command":"run"}}}).to_string(),
    )
    .unwrap();
    pick(&root, "demo");
    let open = read_json(&dir.join("opencode.json")).unwrap();
    assert_eq!(open["mcp"]["servers"]["one"]["command"], json!(["run"]));
    assert_eq!(open["skills"].as_array().unwrap().len(), 1);
    assert_eq!(read_json(&dir.join(".pi/mcp.json")).unwrap(), json!({"mcpServers":{"one":{"command":"run"}}}));
    pick(&root, "none");
    assert!(absent(&dir.join("opencode.json")) && absent(&dir.join(".pi")));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn skips_a_project_with_comments_in_opencode_jsonc() {
    let (root, dir) = setup("lists-jsonc", &["opencode"]);
    fs::write(dir.join("opencode.jsonc"), "// mine\n{}\n").unwrap();
    assert!(pick(&root, "demo").contains("cannot keep comments"));
    assert!(!dir.join("opencode.json").exists());
    assert_eq!(fs::read_to_string(dir.join("opencode.jsonc")).unwrap(), "// mine\n{}\n");
    fs::remove_dir_all(root).unwrap();
}
