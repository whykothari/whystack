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

fn made_up(name: &str) -> PathBuf {
    let home = fs::canonicalize(std::env::temp_dir()).unwrap().join(format!("from-mac-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    for tool in ["claude", "codex"] {
        put(
            &home,
            &format!("bin/{tool}"),
            "#!/bin/sh\necho \"${0##*/} $*\" >> \"$HOME/tmp/log\"\ncase \"$*\" in\n*\"plugin marketplace list\"*) [ ! -f \"$HOME/tmp/deaf\" ] || exit 1; echo '[]' ;;\n*--json*) echo '[]' ;;\n\"plugin add echo\"*) [ ! -f \"$HOME/tmp/stop\" ] || . \"$HOME/tmp/stop\" ;;\nesac\n",
        );
        fs::set_permissions(home.join("bin").join(tool), fs::Permissions::from_mode(0o755)).unwrap();
    }
    put(&home, "pkg/bin/whystack", "");
    put(&home, "pkg/.claude-plugin/marketplace.json", r#"{"name":"whystack-plugins"}"#);
    fs::create_dir(home.join("tmp")).unwrap();
    home
}

fn inner(home: &Path, name: &str) -> (bool, String) {
    let out = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", &format!("new_stack::from_mac::tests::{name}"), "--ignored", "--nocapture"])
        .env_clear()
        .env("HOME", home)
        .env("TMPDIR", home.join("tmp"))
        .env("PATH", format!("{}:/usr/bin:/bin", home.join("bin").display()))
        .env("WHYSTACK_BIN", home.join("pkg/bin/whystack"))
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    (out.status.success() && text.contains("1 passed"), text)
}

fn child(name: &str) {
    let home = made_up(&name.replace("::", "-"));
    let (ok, text) = inner(&home, name);
    assert!(ok, "{text}");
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

    assert_eq!(fs::read_link(home.join(".local/bin/whystack")).unwrap(), home.join("pkg/bin/whystack"));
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
    put(&home, "tmp/deaf", "");
    let why = apply(&want, None).unwrap_err();
    assert!(why.contains("plugin marketplace list"), "{why}");
    assert_eq!(state_of(&home), before);
    assert!(!fs::read_to_string(home.join("tmp/log")).unwrap().contains("marketplace add"));
    fs::remove_file(home.join("tmp/deaf")).unwrap();

    put(&home, "tmp/stop", "exit 1");
    let why = apply(&want, None).unwrap_err();
    assert!(why.contains("codex plugin failed") && !why.contains("stays in"), "{why}");
    assert_eq!(state_of(&home), before);
    assert!(!home.join(".whystack/stack").exists());
    assert!(!home.join(".whystack/state/connected.json").exists());
    let log = fs::read_to_string(home.join("tmp/log")).unwrap();
    for tool in ["claude", "codex"] {
        assert!(log.contains(&format!("{tool} plugin marketplace remove whystack-home\n")), "{log}");
    }

    let link = home.join(".agents/skills/draw");
    put(&home, "tmp/stop", &format!("rm '{0}'; echo mine > '{0}'; exit 1", link.display()));
    let why = apply(&want, None).unwrap_err();
    assert!(why.contains("Your stack stays in ~/.whystack/stack"), "{why}");
    assert!(home.join(".whystack/stack/skills/draw/SKILL.md").is_file());
    assert_eq!(fs::read_to_string(link).unwrap(), "mine\n");
    assert_eq!(whystack_providers::agents::connected_agents::load().unwrap().connected, want.agents);
}

#[test]
fn a_killed_setup_can_run_again() {
    let home = made_up("killed");
    put(&home, ".whystack/state/vault.key", &"0a".repeat(32));
    fill(&home);
    let before = state_of(&home);
    put(&home, "tmp/stop", "kill -9 $PPID; exit 1");
    let (ok, text) = inner(&home, "again");
    assert!(!ok, "{text}");
    let stack = home.join(".whystack/stack");
    assert!(stack.is_dir() && state_of(&home) != before);
    fs::remove_file(home.join("tmp/stop")).unwrap();
    put(&home, ".whystack/stack/mine.txt", "mine");
    let (ok, text) = inner(&home, "again");
    assert!(!ok && text.contains("is not empty"), "{text}");
    fs::remove_file(stack.join("mine.txt")).unwrap();
    let (ok, text) = inner(&home, "again");
    assert!(ok, "{text}");
    let rooms = |dir: &str| {
        let names = fs::read_dir(home.join(dir)).unwrap().flatten().map(|e| e.file_name().into_string().unwrap());
        names.filter(|n| n.starts_with(leftover::ROOM)).count()
    };
    assert_eq!(rooms(".whystack") + rooms("tmp"), 0);
    let (ok, text) = inner(&home, "undone");
    assert!(ok, "{text}");
    assert_eq!(state_of(&home), before);
    fs::remove_dir_all(home).unwrap();
}

#[test]
#[ignore = "runs in its own process with a made-up home"]
fn again() {
    apply(&here().1, None).unwrap();
}

#[test]
#[ignore = "runs in its own process with a made-up home"]
fn undone() {
    whystack_stack::find_stack::load();
    crate::undo(crate::Env::load().unwrap(), Path::new("")).unwrap();
}

#[test]
fn moves_renamed_skills_and_shows_each_path() {
    child("renamed");
}

#[test]
#[ignore = "runs in its own process with a made-up home"]
fn renamed() {
    let (home, _) = here();
    let want = Want::new(&["codex".to_string()]).unwrap();
    whystack_stack::find_stack::load();
    connected(&["claude"]);
    skill(&home, ".agents/skills", "My_Skill", "one");
    skill(&home, ".agents/skills", "PDF", "two");
    skill(&home, ".agents/skills", "foo", &TOKEN.concat());
    skill(&home, ".codex/skills", "foo", "clean");
    skill(&home, ".codex/skills", "bar", "three");
    put(&home, ".local/bin/whystack", "my own file");
    let before = state_of(&home);
    let plan = preview(&want).unwrap();
    let rows: Vec<&str> = plan["files"].as_array().unwrap().iter().map(|r| r["path"].as_str().unwrap()).collect();
    for path in ["~/.agents/skills/my-skill", "~/.agents/skills/bar", "~/.agents/styles", "~/.codex/plugins"] {
        assert!(rows.contains(&path), "{path} {rows:?}");
    }
    assert!(!rows.iter().any(|path| path.starts_with("~/.claude") || path.starts_with("~/.local")), "{rows:?}");
    assert!(plan["left"].as_array().unwrap().iter().any(|l| l["kind"] == "command"));

    apply(&want, plan["sum"].as_str()).unwrap();
    let skills = home.join(".whystack/stack/skills");
    let mut found: Vec<String> = fs::read_dir(home.join(".agents/skills"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().into_string().unwrap())
        .collect();
    found.sort();
    assert_eq!(found, ["bar", "foo", "my-skill", "pdf"]);
    for name in ["bar", "my-skill", "pdf"] {
        assert_eq!(fs::read_link(home.join(".agents/skills").join(name)).unwrap(), skills.join(name));
    }
    assert!(!home.join(".agents/skills/foo").is_symlink());
    assert_eq!(fs::read_link(home.join(".codex/skills/foo")).unwrap(), skills.join("foo"));
    assert!(!home.join(".codex/skills/bar").exists() && !home.join(".claude").exists());
    assert_eq!(fs::read_to_string(home.join(".local/bin/whystack")).unwrap(), "my own file");
    let log = fs::read_to_string(home.join("tmp/log")).unwrap();
    assert!(!log.contains("claude plugin"), "{log}");
    let state = whystack_providers::agents::connected_agents::load().unwrap();
    assert_eq!(state.connected, ["codex"]);

    crate::undo(crate::Env::load().unwrap(), Path::new("")).unwrap();
    assert_eq!(state_of(&home), before);
}

fn connected(ids: &[&str]) {
    let ids: Vec<String> = ids.iter().map(|id| id.to_string()).collect();
    let state =
        whystack_providers::agents::connected_agents::State { connected: ids.clone(), seen: ids, ..Default::default() };
    whystack_providers::agents::connected_agents::store(&state).unwrap();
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

mod crash;
mod restore;
