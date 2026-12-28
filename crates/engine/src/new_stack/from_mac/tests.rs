use super::*;
use crate::new_stack::project_items;
use std::collections::BTreeMap;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::process::Command;
use whystack_stack::stack_files::{read_json, toml_json};

const TOKEN: [&str; 2] = ["ghp", "_a1b2c3d4e5f6g7h8i9j0"];

fn put(home: &Path, rel: &str, text: &str) {
    let file = home.join(rel);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

fn skill(home: &Path, root: &str, name: &str, body: &str) {
    put(home, &format!("{root}/{name}/SKILL.md"), &format!("---\nname: {name}\ndescription: d\n---\n{body}\n"));
}

fn tree(dir: &Path, out: &mut BTreeMap<PathBuf, String>) {
    for entry in fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.ends_with(".whystack") || path.ends_with("bin") || path.ends_with("tmp") {
            continue;
        }
        if let Ok(target) = fs::read_link(&path) {
            out.insert(path, target.display().to_string());
        } else if path.is_dir() {
            tree(&path, out);
        } else {
            out.insert(path.clone(), String::from_utf8_lossy(&fs::read(&path).unwrap()).into_owned());
        }
    }
}

fn state_of(home: &Path) -> BTreeMap<PathBuf, String> {
    let mut out = BTreeMap::new();
    tree(home, &mut out);
    out
}

fn child(name: &str) {
    let home = fs::canonicalize(std::env::temp_dir()).unwrap().join(format!("from-mac-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    for tool in ["claude", "codex"] {
        put(
            &home,
            &format!("bin/{tool}"),
            "#!/bin/sh\ncase \"$*\" in\n*\"add $FAIL_ON\"*) [ -z \"$FAIL_ON\" ] || exit 1 ;;\n*--json*) echo '[]' ;;\nesac\n",
        );
        fs::set_permissions(home.join("bin").join(tool), fs::Permissions::from_mode(0o755)).unwrap();
    }
    fs::create_dir(home.join("tmp")).unwrap();
    let out = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", &format!("new_stack::from_mac::tests::{name}"), "--ignored", "--nocapture"])
        .env_clear()
        .env("HOME", &home)
        .env("TMPDIR", home.join("tmp"))
        .env("PATH", format!("{}:/usr/bin:/bin", home.join("bin").display()))
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success() && text.contains("1 passed"), "{text}");
    fs::remove_dir_all(home).unwrap();
}

fn fill(home: &Path) {
    let token = TOKEN.concat();
    skill(home, ".agents/skills", "draw", "one");
    skill(home, ".codex/skills", "draw", "two");
    skill(home, ".codex/skills", "Paint It", "three");
    skill(home, ".codex/skills/.system", "own", "four");
    skill(home, ".claude/skills", "leaky", &token);
    fs::create_dir_all(home.join(".claude/skills")).unwrap();
    symlink(home.join(".agents/skills/draw"), home.join(".claude/skills/draw")).unwrap();
    put(home, ".claude/CLAUDE.md", "my rules\n");
    put(home, ".agents/styles/mine.md", "style\n");
    put(home, ".claude/agents/helper.md", "help\n");
    let hook = |c: &str| json!({ "type": "command", "command": c });
    put(
        home,
        ".claude/settings.json",
        &json!({
            "permissions": { "allow": ["Bash(ls)"] },
            "env": { "SOME_TOKEN": token },
            "hooks": { "Stop": [{ "hooks": [hook("echo both"), hook(&format!("curl -H 'Authorization: Bearer {token}'"))] }] },
            "enabledPlugins": { "pen@shop": true, "local@mine": true },
        })
        .to_string(),
    );
    put(
        home,
        ".claude/plugins/known_marketplaces.json",
        r#"{"shop":{"source":{"source":"github","repo":"owner/shop"}},"mine":{"source":{"source":"directory","path":"/x"}}}"#,
    );
    put(
        home,
        ".claude.json",
        &json!({ "mcpServers": {
            "docs": { "type": "http", "url": "https://docs.example.com/mcp" },
            "keyed": { "command": "npx", "env": { "API_TOKEN": token } },
            "clash": { "command": "npx", "args": ["one"] },
        }, "projects": { "/some/place": {} } })
        .to_string(),
    );
    put(
        home,
        ".codex/config.toml",
        "# my note\nmodel = \"x\"\n\n[mcp_servers.docs]\nurl = \"https://docs.example.com/mcp\"\n\n[mcp_servers.clash]\ncommand = \"npx\"\nargs = [\"two\"]\n",
    );
    put(home, ".codex/hooks.json", &json!({ "hooks": { "Stop": [{ "hooks": [hook("echo both")] }] } }).to_string());
}

fn here() -> (PathBuf, Want) {
    let agents = ["claude", "codex"].map(str::to_string);
    let want = Want::new(&agents).unwrap();
    (want.home.clone(), want)
}

fn names(plan: &Value, kind: &str) -> Vec<String> {
    let rows = plan["items"][kind].as_array().unwrap();
    rows.iter().map(|r| r["name"].as_str().unwrap().to_string()).collect()
}

#[test]
fn moves_everything_and_undo_puts_it_back() {
    child("full");
}

#[test]
#[ignore = "runs in its own process with a made-up home"]
fn full() {
    let (home, want) = here();
    fill(&home);
    let before = state_of(&home);
    let plan = preview(&want).unwrap();
    assert_eq!(state_of(&home), before);
    assert!(!home.join(".whystack").exists());
    assert_eq!(names(&plan, "skills"), ["draw", "paint-it", "draw-codex"]);
    assert_eq!(names(&plan, "servers"), ["docs", "clash", "clash-codex"]);
    assert_eq!(names(&plan, "hooks"), ["echo"]);
    assert_eq!(names(&plan, "plugins"), ["pen@shop"]);
    assert_eq!(plan["trust"], json!(["echo"]));
    assert!(!plan.to_string().contains(&TOKEN.concat()));
    let left: Vec<&str> = plan["left"].as_array().unwrap().iter().map(|l| l["name"].as_str().unwrap()).collect();
    for name in ["leaky", "keyed", "local@mine", "helper"] {
        assert!(left.contains(&name), "{name} {left:?}");
    }

    put(&home, ".agents/skills/draw/more.md", "new\n");
    let sum = plan["sum"].as_str();
    assert_eq!(apply(&want, sum).unwrap_err(), STALE);
    assert!(!home.join(".whystack/stack").exists());
    fs::remove_file(home.join(".agents/skills/draw/more.md")).unwrap();
    apply(&want, sum).unwrap();

    let stack = home.join(".whystack/stack");
    for at in [".agents/skills/draw", ".claude/skills/draw", ".agents/skills/draw-codex"] {
        let name = at.rsplit('/').next().unwrap();
        assert_eq!(fs::read_link(home.join(at)).unwrap(), stack.join("skills").join(name));
    }
    assert!(!home.join(".codex/skills/draw").exists());
    assert!(home.join(".codex/skills/.system/own/SKILL.md").is_file());
    assert!(fs::read_to_string(stack.join("skills/draw-codex/SKILL.md")).unwrap().contains("name: draw-codex\n"));
    assert_eq!(fs::read_to_string(home.join(".claude/CLAUDE.md")).unwrap(), "my rules\n");
    assert!(!home.join(".agents/styles").is_symlink());
    let settings = read_json(&home.join(".claude/settings.json")).unwrap();
    assert!(!settings["hooks"].to_string().contains("echo both"));
    assert_eq!(settings["enabledPlugins"]["echo@whystack-home"], true);
    assert_eq!(settings["enabledPlugins"]["clash@whystack-home"], true);
    assert_eq!(settings["enabledPlugins"]["clash-codex@whystack-home"], false);
    assert!(!fs::read_to_string(home.join(".codex/hooks.json")).unwrap().contains("echo both"));
    let servers = read_json(&home.join(".claude.json")).unwrap()["mcpServers"].clone();
    assert_eq!(servers.as_object().unwrap().keys().collect::<Vec<_>>(), ["keyed"]);
    let config = toml_json(&home.join(".codex/config.toml")).unwrap();
    assert!(config["mcp_servers"].is_null());
    assert_eq!(config["plugins"]["clash-codex@whystack-home"]["enabled"], true);
    let core = toml_json(&stack.join("roles/core/core/core.toml")).unwrap();
    assert_eq!(core["skills"], json!(["draw", "draw-codex", "paint-it"]));
    assert_eq!(core["inherit"], json!(["echo", "docs", "clash", "clash-codex"]));
    let mut stack_files = BTreeMap::new();
    tree(&stack, &mut stack_files);
    assert!(stack_files.values().all(|text| !text.contains(&TOKEN.concat())));
    assert_eq!(whystack_stack::Stack::load(&stack).unwrap().check(), Vec::<String>::new());

    crate::undo(crate::Env::load().unwrap(), Path::new("")).unwrap();
    assert_eq!(state_of(&home), before);
}

#[test]
fn a_failed_command_restores_everything() {
    child("failed");
}

#[test]
#[ignore = "runs in its own process with a made-up home"]
fn failed() {
    let (home, want) = here();
    fill(&home);
    let before = state_of(&home);
    put(&home, "bin/codex", "#!/bin/sh\ncase \"$*\" in *\"plugin add\"*) exit 1 ;; esac\n");
    assert!(apply(&want, None).unwrap_err().contains("codex plugin failed"));
    assert_eq!(state_of(&home), before);
    assert!(!home.join(".whystack/stack").exists());
}

#[test]
fn a_new_workspace_copies_its_items_once() {
    child("workspace");
}

#[test]
#[ignore = "runs in its own process with a made-up home"]
fn workspace() {
    let (home, want) = here();
    skill(&home, ".agents/skills", "draw", "one");
    apply(&want, None).unwrap();
    let work = home.join("work");
    for name in ["app", "site"] {
        fs::create_dir_all(work.join(name).join(".git")).unwrap();
    }
    skill(&work, "app/.claude/skills", "draw", "other");
    skill(&work, "site/.agents/skills", "draw", "one");
    let hook = json!({ "hooks": { "Stop": [{ "hooks": [{ "type": "command", "command": "echo app" }] }] } });
    put(&work, "app/.claude/settings.json", &hook.to_string());
    let server = json!({ "mcpServers": { "docs": { "command": "npx", "env": { "API_TOKEN": TOKEN.concat() } } } });
    put(&work, "app/.mcp.json", &server.to_string());
    put(&work, "site/.mcp.json", r#"{"mcpServers":{"docs":{"command":"/opt/x"}}}"#);
    let before = state_of(&home);
    let body = json!({ "path": work }).to_string();
    let answer: Value = serde_json::from_str(&project_items::add_json(&body).unwrap()).unwrap();
    let rows: Vec<String> = answer["copied"].as_array().unwrap().iter().map(|r| r["name"].to_string()).collect();
    assert_eq!(rows, ["\"draw-app\"", "\"echo\"", "\"docs\""], "{answer}");
    assert_eq!(answer["copyErrors"].as_array().unwrap().len(), 1);
    assert_eq!(state_of(&home), before);
    let stack = home.join(".whystack/stack");
    let mcp = fs::read_to_string(stack.join("plugins/docs/mcp.json")).unwrap();
    assert!(mcp.contains("${API_TOKEN}") && !mcp.contains(&TOKEN.concat()));
    assert_eq!(toml_json(&stack.join("roles/core/core/core.toml")).unwrap()["skills"], json!(["draw"]));
    let settings = toml_json(&stack.join("agents/stack.toml")).unwrap();
    assert_eq!(settings["claude"]["enabledPlugins"]["echo@whystack-home"], false);
    let again: Value = serde_json::from_str(&project_items::add_json(&body).unwrap()).unwrap();
    assert_eq!(again["copied"], json!([]));
}
