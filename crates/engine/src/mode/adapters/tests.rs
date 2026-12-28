use super::*;
use crate::mode::{
    Seen, mode_steps, stop_mode,
    tests::{env, scratch},
};
use whystack_providers::agents::connected_agents::{FILE, State};

fn round_trip(ids: &[&str], rel: &str, before: &str, expected: &str) {
    let root = scratch(&ids.join("-"));
    let dir = root.join("p");
    let file = dir.join(rel);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, before).unwrap();
    let mut ctx = Ctx::new(env(&root), "mode", false).unwrap();
    let state = State::from_json(&json!({"connected":ids,"seen":ids}));
    fs::write(ctx.env.state.join(FILE), state.to_json().to_string()).unwrap();
    let role = root.join("stack/roles/team/demo");
    fs::create_dir_all(&role).unwrap();
    fs::write(role.join("demo.toml"), "inherit = ['tools']\nmcp_off = ['off']\n").unwrap();
    let tool = root.join("stack/plugins/tools");
    fs::create_dir_all(&tool).unwrap();
    let mut servers = json!({
        "local":{"type":"stdio","command":"run","args":["demo"],"env":{"TOKEN":"fixture-credential-483","LANG":"en"}},
        "web":{"type":"streamable-http","url":"https://example.org/mcp","headers":{"X-Key":{"sealed":[1,2]},"Authorization":"Bearer ${ACCESS}"}},
        "off":{"type":"stdio","command":"disabled"}
    });
    if ids == ["antigravity"] {
        servers["public"] = json!({"type":"streamable-http","url":"https://example.org/mcp"});
        servers["plain"] = json!({"type":"stdio","command":"run","env":{"LANG":"en"}});
    }
    fs::write(tool.join("mcp.json"), json!({"mcpServers":servers}).to_string()).unwrap();
    let seen = Seen { dir: dir.clone(), main: None, owned: None, stale: None, had: false };
    mode_steps::apply_mode(&mut ctx, &ModeAsk::default(), &seen, "demo", String::new(), vec![]).unwrap();
    let row = ctx.owned(&dir).unwrap().unwrap();
    let text = ctx.view.read(&file).unwrap().unwrap();
    assert_eq!(text, expected);
    assert!(!row.to_json().to_string().contains("fixture-credential-483"));
    assert_eq!(stop_mode::owned_files(&row).len(), 1 + usize::from(ids.contains(&"copilot")));
    let setup = project_grid::setup(&dir, Some(&row), &state);
    for agent in setup["agents"].as_array().unwrap() {
        assert_eq!(agent["writer"], true);
        assert_eq!(agent["state"], "set");
        assert_eq!(agent["files"][0]["path"], rel);
        assert_eq!(agent["servers"][0]["vars"], json!(["TOKEN"]));
        assert_eq!(agent["servers"][0]["skipped"], ids == ["antigravity"]);
    }
    if ids == ["antigravity"] {
        assert_eq!(ctx.out.iter().filter(|l| format!("{l:?}").contains("Antigravity cannot read secrets")).count(), 2);
    }
    stop_mode::unuse(&mut ctx, &dir, Some(&row)).unwrap();
    assert_eq!(ctx.view.read(&file).unwrap().unwrap(), before);
    fs::remove_dir_all(root).unwrap();
}

fn shared(ids: &[&str], token: &str, key: &str, auth: &str) {
    let prior = json!({"mcpServers":{"mine":{"command":"keep"}}});
    let mut expected = json!({"mcpServers":{
        "mine":{"command":"keep"},
        "local":{"command":"run","args":["demo"],"env":{"TOKEN":token,"LANG":"en"}},
        "web":{"url":"https://example.org/mcp","headers":{"X-Key":key,"Authorization":auth},"type":"http"}
    }});
    if ids == ["copilot"] {
        expected["mcpServers"]["local"]["type"] = json!("local");
        expected["mcpServers"]["local"]["tools"] = json!(["*"]);
    }
    round_trip(ids, ".mcp.json", &json_paths::pretty(&prior), &json_paths::pretty(&expected));
}

#[test]
fn copilot() {
    shared(&["copilot"], "${TOKEN}", "${X_KEY}", "Bearer ${ACCESS}")
}
#[test]
fn muse() {
    shared(&["muse"], "${TOKEN:-}", "${X_KEY:-}", "Bearer ${ACCESS:-}")
}
#[test]
fn shared_owner() {
    shared(&["copilot", "muse"], "${TOKEN:-}", "${X_KEY:-}", "Bearer ${ACCESS:-}")
}
#[test]
fn vscode() {
    round_trip(
        &["vscode"],
        ".vscode/mcp.json",
        &json_paths::pretty(&json!({"servers":{}})),
        &json_paths::pretty(&json!({"servers":{
            "local":{"command":"run","args":["demo"],"env":{"TOKEN":"${env:TOKEN}","LANG":"en"},"type":"stdio"},
            "web":{"url":"https://example.org/mcp","headers":{"X-Key":"${env:X_KEY}","Authorization":"Bearer ${env:ACCESS}"},"type":"http"}
        }})),
    );
}
#[test]
fn cursor() {
    round_trip(
        &["cursor"],
        ".cursor/mcp.json",
        "{}\n",
        &json_paths::pretty(&json!({"mcpServers":{
            "local":{"command":"run","args":["demo"],"env":{"TOKEN":"${env:TOKEN}","LANG":"en"}},
            "web":{"url":"https://example.org/mcp","headers":{"X-Key":"${env:X_KEY}","Authorization":"Bearer ${env:ACCESS}"}}
        }})),
    );
}
#[test]
fn opencode() {
    round_trip(
        &["opencode"],
        "opencode.json",
        "{}\n",
        &json_paths::pretty(&json!({"mcp":{"servers":{
            "local":{"type":"local","command":["run","demo"],"environment":{"TOKEN":"{env:TOKEN}","LANG":"en"}},
            "web":{"url":"https://example.org/mcp","headers":{"X-Key":"{env:X_KEY}","Authorization":"Bearer {env:ACCESS}"},"type":"remote"},
            "off":{"disabled":true}
        }}})),
    );
}
#[test]
fn grok() {
    round_trip(
        &["grok"],
        ".grok/config.toml",
        "keep = true\n",
        r#"keep = true

[mcp_servers.local]
command = "run"
args = ["demo"]

[mcp_servers.local.env]
TOKEN = "${TOKEN}"
LANG = "en"

[mcp_servers.web]
url = "https://example.org/mcp"

[mcp_servers.web.headers]
X-Key = "${X_KEY}"
Authorization = "Bearer ${ACCESS}"

[mcp_servers.off]
enabled = false
command = "disabled"
"#,
    );
}
#[test]
fn antigravity_skips_secrets() {
    round_trip(
        &["antigravity"],
        ".agents/mcp_config.json",
        "{}\n",
        &json_paths::pretty(&json!({"mcpServers":{
            "public":{"serverUrl":"https://example.org/mcp"},
            "plain":{"command":"run","env":{"LANG":"en"}},
            "off":{"disabled":true}
        }})),
    );
}

#[test]
fn tracks_new_files_and_keeps_edited_servers() {
    let root = scratch("mode-servers");
    let dir = root.join("p");
    let role = root.join("stack/roles/team/demo");
    let plugin = root.join("stack/plugins/tools");
    for folder in [&role, &plugin, &root.join("state")] {
        fs::create_dir_all(folder).unwrap();
    }
    fs::write(role.join("demo.toml"), "inherit = ['tools']\n").unwrap();
    fs::write(
        plugin.join("mcp.json"),
        json!({"mcpServers":{"first":{"type":"stdio","command":"run"},"second":{"type":"stdio","command":"extra"}}})
            .to_string(),
    )
    .unwrap();
    fs::write(
        root.join("state").join(FILE),
        json!({"connected":["opencode","cursor"],"seen":["opencode"]}).to_string(),
    )
    .unwrap();
    let apply = |name: &str| {
        let ask = ModeAsk { dir: dir.clone(), name: Some(name.to_string()), yes: true, ..Default::default() };
        let mut e = env(&root);
        e.added.push(dir.clone());
        let result = apply_with(e, &ask, None);
        assert!(result.ok, "{:?}", result.out);
    };
    let file = dir.join("opencode.json");
    apply("demo");
    assert!(file.exists() && !dir.join(".cursor/mcp.json").exists());
    crate::undo(env(&root), &dir).unwrap();
    assert!(!file.exists());
    apply("demo");
    let db = whystack_base::database::open_in(&root.join("state")).unwrap();
    let differs = || {
        let rows = project_modes::all(&db).unwrap();
        project_grid::grid(&[], std::slice::from_ref(&dir), &[], rows).unwrap()["other"][0]["differs"].clone()
    };
    assert_eq!(differs(), false);
    let mut data = whystack_stack::stack_files::read_json(&file).unwrap();
    data["mcp"]["servers"]["first"]["command"] = json!(["custom"]);
    fs::write(&file, data.to_string()).unwrap();
    assert_eq!(differs(), true);
    apply("none");
    let after = whystack_stack::stack_files::read_json(&file).unwrap();
    assert_eq!(after["mcp"]["servers"], json!({"first":{"type":"local","command":["custom"],"environment":{}}}));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn drops_embedded_credentials_and_rewrites_url_variables() {
    let input = json!({"type":"streamable-http","url":"https://example.org/${TENANT}/mcp","headers":{
        "Authorization":"Bearer literal", "X-Auth":"${CUSTOM:-unsafe}", "X-Token":"${PREFIX}-unsafe",
        "Accept":"application/json"
    }});
    let (safe, vars) = references::prepare(Shared, true, "web", input).unwrap();
    assert_eq!(
        safe,
        json!({"type":"streamable-http","url":"https://example.org/${TENANT:-}/mcp","headers":{
            "Authorization":"${AUTHORIZATION:-}","X-Auth":"${CUSTOM:-}","X-Token":"${X_TOKEN:-}","Accept":"application/json"
        }})
    );
    assert_eq!(json!(vars), json!(["AUTHORIZATION", "CUSTOM", "TENANT", "X_TOKEN"]));
}

#[test]
fn keeps_a_plain_stdio_server_with_a_url_argument() {
    let input = json!({"type":"stdio","command":"uvx","args":["--from","git+https://projects.blender.org/lab/blender_mcp.git","blender-mcp"]});
    let (safe, vars) = references::prepare(Cursor, false, "blender", input.clone()).unwrap();
    assert_eq!(safe, input);
    assert!(vars.is_empty());
}
