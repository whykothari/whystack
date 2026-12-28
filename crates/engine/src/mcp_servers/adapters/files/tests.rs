use super::*;
use whystack_providers::mcp_servers::sync::own;

const OFF_KEY: [&str; 5] = ["antigravity", "copilot", "grok", "opencode", "pi"];

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("whystack-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

fn put(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn save(edit: Option<Edit>) {
    for file in edit.into_iter().flat_map(|e| e.files) {
        match file.text {
            Some(text) => put(&file.path, &text),
            None => fs::remove_file(&file.path).unwrap(),
        }
    }
}

fn read(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok()
}

fn toggle(agent: &'static str, home: &Path, name: &str, on: bool) -> Result<(), String> {
    let live = own(agent, home);
    let copy = json!({ "type": "stdio", "command": "npx", "args": ["-y", "new"], "env": { "MODE": "ro" } });
    let all = json!({ agent: { "new": copy } }).as_object().cloned().unwrap();
    let mine = live.get(name).and_then(Value::as_object);
    Files(agent).home_edit(Toggle { home, name, all, mine }, on).map(save)
}

fn seed(agent: &str) -> &'static str {
    match agent {
        "grok" => {
            "# mine\nmodel = \"x\"\n\n[mcp_servers.docs]\n# keep\ncommand = \"npx\"\nargs = [\"-y\"]\n\n[mcp_servers.docs.env]\nA = \"1\"\n"
        }
        "opencode" => {
            "{\n  \"theme\": \"x\",\n  \"mcp\": {\n    \"servers\": {\n      \"docs\": {\n        \"type\": \"local\",\n        \"command\": [\n          \"npx\"\n        ]\n      }\n    }\n  }\n}\n"
        }
        "vscode" => "{\n  \"servers\": {\n    \"docs\": {\n      \"command\": \"npx\"\n    }\n  }\n}\n",
        _ => "{\n  \"other\": 1,\n  \"mcpServers\": {\n    \"docs\": {\n      \"command\": \"npx\"\n    }\n  }\n}\n",
    }
}

fn trust(home: &Path, dir: &Path) {
    let dir = dir.canonicalize().unwrap();
    let grok = format!("[folders.\"{}\"]\ntrusted = true\n", dir.display());
    put(&home.join(".grok/trusted_folders.toml"), &grok);
    put(&home.join(".pi/agent/trust.json"), &json!({ dir.to_str().unwrap(): true }).to_string());
}

#[test]
fn turns_a_home_server_off_and_on_again() {
    for agent in OFF_KEY {
        let home = scratch(&format!("mcp-home-{agent}"));
        let path = configs::config_path(agent, &home, false).unwrap();
        put(&path, seed(agent));
        toggle(agent, &home, "docs", false).unwrap();
        assert_eq!(own(agent, &home)["docs"]["enabled"], false, "{agent}");
        toggle(agent, &home, "docs", true).unwrap();
        assert_eq!(own(agent, &home)["docs"]["enabled"], true, "{agent}");
        assert_eq!(read(&path).as_deref(), Some(seed(agent)), "{agent}");
        fs::remove_dir_all(&home).unwrap();
    }
}

#[test]
fn adds_a_server_to_each_agent() {
    for agent in OFF_KEY.into_iter().chain(["cursor", "vscode"]) {
        let home = scratch(&format!("mcp-add-{agent}"));
        let path = configs::config_path(agent, &home, false).unwrap();
        toggle(agent, &home, "new", true).unwrap();
        assert_eq!(own(agent, &home)["new"]["env"], json!({ "MODE": "ro" }), "{agent}");
        put(&path, seed(agent));
        toggle(agent, &home, "new", true).unwrap();
        assert_eq!(own(agent, &home).len(), 2, "{agent}");
        if configs::removes_entry(agent) {
            let edit = Files(agent).change_home(Edit::default(), &home, "new", Change::Remove).unwrap();
            save(Some(edit));
            assert_eq!(read(&path).as_deref(), Some(seed(agent)), "{agent}");
        }
        fs::remove_dir_all(&home).unwrap();
    }
}

#[test]
fn grok_keeps_a_list_for_servers_of_other_agents() {
    let home = scratch("mcp-inherit");
    let path = home.join(".grok/config.toml");
    put(&home.join(".claude.json"), r#"{"mcpServers":{"docs":{"command":"npx"}}}"#);
    let text = "# mine\nmodel = \"x\"\n\n[ui]\nx = 1\n";
    put(&path, text);
    toggle("grok", &home, "docs", false).unwrap();
    assert!(read(&path).unwrap().contains("model = \"x\"\ndisabled_mcp_servers = [\"docs\"]\n"));
    toggle("grok", &home, "docs", true).unwrap();
    assert_eq!(read(&path).as_deref(), Some(text));
    fs::remove_dir_all(&home).unwrap();
}

#[test]
fn refuses_files_that_it_cannot_keep() {
    let home = scratch("mcp-refuse");
    let path = home.join(".cursor/mcp.json");
    put(&path, "{\n  // mine\n  \"mcpServers\": {}\n}\n");
    assert!(toggle("cursor", &home, "new", true).unwrap_err().contains("comments"));
    put(&path, "{");
    assert!(toggle("cursor", &home, "new", true).unwrap_err().contains("Invalid JSON"));
    put(&home.join(".pi/agent/mcp.json"), r#"{"mcpServers":{"new":{"command":3}}}"#);
    assert!(toggle("pi", &home, "new", true).is_ok());
    assert!(read(&home.join(".pi/agent/mcp.json")).unwrap().contains('3'));
    fs::remove_dir_all(&home).unwrap();
}

#[test]
fn turns_a_home_server_off_in_one_project() {
    for agent in OFF_KEY {
        let home = scratch(&format!("mcp-project-{agent}"));
        let dir = home.join("p");
        put(&configs::config_path(agent, &home, false).unwrap(), seed(agent));
        fs::create_dir_all(&dir).unwrap();
        let set = |on| Files(agent).project_edit(&home, &dir, "docs", on).map(save);
        if matches!(agent, "grok" | "pi") {
            assert!(set(false).unwrap_err().contains("Trust this project"));
            trust(&home, &dir);
        }
        let path = match agent {
            "copilot" => dir.join(configs::COPILOT_LOCAL),
            _ => configs::config_path(agent, &dir, true).unwrap(),
        };
        set(false).unwrap();
        let text = read(&path).unwrap();
        assert!(text.contains("docs") && !text.contains("npx"), "{agent}: {text}");
        set(true).unwrap();
        assert_eq!(read(&path), None, "{agent}");
        fs::remove_dir_all(&home).unwrap();
    }
}

#[test]
fn switches_a_server_of_the_project_itself() {
    for agent in ["antigravity", "grok", "opencode", "pi"] {
        let home = scratch(&format!("mcp-own-{agent}"));
        let dir = home.join("p");
        let path = configs::config_path(agent, &dir, true).unwrap();
        put(&path, seed(agent));
        trust(&home, &dir);
        let set = |on| Files(agent).project_edit(&home, &dir, "docs", on).map(save);
        set(false).unwrap();
        assert_ne!(read(&path).as_deref(), Some(seed(agent)), "{agent}");
        set(true).unwrap();
        assert_eq!(read(&path).as_deref(), Some(seed(agent)), "{agent}");
        fs::remove_dir_all(&home).unwrap();
    }
    assert!(Files("cursor").project_edit(Path::new("/x"), Path::new("/x/p"), "docs", false).is_err());
}

#[test]
fn a_server_that_is_off_at_home_stays_off_in_a_project() {
    for (agent, works) in [("opencode", false), ("pi", true)] {
        let home = scratch(&format!("mcp-off-{agent}"));
        let dir = home.join("p");
        fs::create_dir_all(&dir).unwrap();
        trust(&home, &dir);
        put(&configs::config_path(agent, &home, false).unwrap(), seed(agent));
        toggle(agent, &home, "docs", false).unwrap();
        let set = |on| Files(agent).project_edit(&home, &dir, "docs", on).map(save);
        assert_eq!(set(true).is_ok(), works, "{agent}");
        if works {
            assert!(read(&dir.join(".pi/mcp.json")).unwrap().contains("true"));
            set(false).unwrap();
            assert_eq!(read(&dir.join(".pi/mcp.json")), None);
        }
        fs::remove_dir_all(&home).unwrap();
    }
}
