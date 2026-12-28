use super::*;
use std::fs;
use std::os::unix::fs::symlink;
use whystack_base::{
    file_hash,
    run_program::{self, Spec},
};

#[test]
fn keeps_safe_fields() {
    let registry = json!({ "agents": [
        { "id": "muse-code", "name": "Muse Code", "version": "1.4.24", "authors": ["Meta"],
          "website": "javascript:alert(1)",
          "distribution": { "binary": {} } },
        { "id": "../bad", "name": "Bad" }
    ]});
    let agents = slim(&registry);
    assert_eq!(agents.len(), 1);
    assert_eq!(agents[0]["provider"], "muse");
    assert_eq!(agents[0]["website"], Value::Null);
    assert_eq!(agents[0]["distribution"], json!(["binary"]));
}

fn temp(name: &str) -> binary::Temp {
    let path = std::env::temp_dir().join(format!("whystack-acp-{name}-{}", std::process::id()));
    fs::create_dir(&path).unwrap();
    binary::Temp(path)
}

#[test]
fn company_names() {
    for (author, expected) in [
        ("openai, Inc. <contact>", "OpenAI"),
        ("ANTHROPIC PBC", "Anthropic"),
        ("Example Co., Ltd.", "Example"),
        ("xai LLC", "xAI"),
        ("", "Tool"),
    ] {
        assert_eq!(company(&[author.into(), "Other".into()], "Tool"), expected);
    }
}

fn entry(dist: Value) -> Value {
    slim(&json!({"agents":[{"id":"example", "distribution":dist}]})).remove(0)
}

#[test]
fn rejects_untrusted_install_fields() {
    for spec in ["-g", "a b", "a;sh", "a/../b", "@org/pkg@--arg", "git+https://example.org", "@org/../cmd", "pkg@"] {
        assert!(way(&entry(json!({"npx":{"package":spec},"uvx":{"package":spec}}))).is_none());
    }
    for cmd in ["", "../bin", "a/../b", "/bin", "././cmd", "a;sh", "cmd\n", "dir//file"] {
        let agent = entry(json!({"binary":{(PLATFORM):{"archive":"https://example.org/a.zip","cmd":cmd}}}));
        assert!(agent["binary"].is_null());
    }
    for url in ["http://example.org", "https://", "https:///bad", "https://a b", "https://a@b"] {
        assert!(https(&json!(url)).is_none());
    }
    for sha in [json!("x".repeat(64)), json!("deadbeef"), json!(42)] {
        let agent = entry(json!({"binary":{(PLATFORM):{"archive":"https://example.org/a","cmd":"a","sha256":sha}}}));
        assert!(way(&agent).is_none());
    }
}

#[test]
fn preferred_install_and_steps() {
    let sum = "a".repeat(64);
    let mut agent = entry(json!({"npx":{"package":"@tools/example@1.2.3"}, "uvx":{"package":"tool==1.2"},
        "binary":{(PLATFORM):{"archive":"https://example.org/a.tar.gz","cmd":"./bin/tool","sha256":sum}}}));
    let plan = |a: &Value| steps("example", way(a).unwrap());
    assert_eq!(plan(&agent)[0]["code"], "npm install -g @tools/example@1.2.3");
    agent["npx"] = Value::Null;
    let lines = plan(&agent);
    assert_eq!(lines[0]["code"], "https://example.org/a.tar.gz");
    assert_eq!(lines[1]["code"], sum);
    assert_eq!(lines[2]["code"], "~/.local/share/whystack/agents/example");
    assert_eq!(lines[3]["code"], "~/.local/bin/tool");
    agent["binary"] = Value::Null;
    assert_eq!(plan(&agent)[0]["code"], "uv tool install tool==1.2");
    for id in ["muse-code", "antigravity-acp", "claude-acp"] {
        agent["id"] = json!(id);
        assert_eq!(way(&agent).is_some(), id != "claude-acp");
    }
}

#[test]
fn installed_rows_ignore_duplicate_paths_and_known_agents() {
    let dir = temp("scan");
    let home = &dir.0;
    let scan = found::Scan { home: home.clone(), npm: Some(home.join("npm")), dirs: vec![home.join("bin")] };
    save(&home.join("npm/@tools/demo/package.json"), r#"{"version":"1.2.3"}"#).unwrap();
    save(&home.join("bin/tool"), "demo").unwrap();
    save(&home.join("bin/claude"), "demo").unwrap();
    save(&home.join(ROOT).join("local/sub/run"), "demo").unwrap();
    symlink(home.join("bin/tool"), home.join("bin/alias")).unwrap();
    let agents = slim(&json!({"agents":[
        {"id":"demo","distribution":{"npx":{"package":"@tools/demo@latest"}}},
        {"id":"local","distribution":{"binary":{(PLATFORM):{"archive":"https://example.org/archive.zip","cmd":"sub/run"}}}},
        {"id":"tool"}, {"id":"alias"}, {"id":"absent"}, {"id":"claude"},
        {"id":"muse-code","distribution":{"npx":{"package":"@tools/demo"}}}
    ]}));
    let mut response = json!({"agents": agents});
    describe(&mut response, &scan);
    let entries = &response["agents"];
    assert_eq!(entries[0]["installed"], true);
    assert_eq!(entries[0]["installable"], true);
    assert_eq!(entries[0]["steps"][0]["code"], "npm install -g @tools/demo@latest");
    assert!(entries[0].get("npx").is_none());
    assert_eq!(entries[4]["installed"], false);
    assert_eq!(entries[4]["installable"], false);
    assert_eq!(entries[4]["steps"], json!([]));
    let rows = scan.rows(&agents);
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0]["version"], "1.2.3");
    assert_eq!(rows[1]["id"], "acp-local");
    assert_eq!(rows[2]["kind"], "registry");
    assert!(rows[2]["version"].is_null());
    let read = json!({"companies":[{"products": rows}]});
    assert!(crate::agents::connected_agents::found_ids(&read).is_empty());
}

fn archive(home: &Path, file: &str, flags: &[&str]) -> Vec<u8> {
    let src = home.join("source");
    save(&src.join(file), "demo").unwrap();
    let archive = home.join("bundle");
    let out =
        run_program::run(Spec::new("/usr/bin/tar").args(flags).arg(&archive).arg("-C").arg(src).arg(".")).unwrap();
    assert!(out.ok);
    fs::read(archive).unwrap()
}

#[test]
fn installs_archive_and_preserves_the_old_install() {
    let dir = temp("tar");
    let home = &dir.0;
    let data = archive(home, "bin/tool", &["-czf"]);
    let sum = file_hash::sha256(&data);
    let bin = Binary { url: "https://example.org/a.tar.gz", cmd: "bin/tool", sha: Some(&sum) };
    let install = |b: &Binary, bytes: &[u8]| binary::install(home, "demo", b, "test", bytes);
    let link = install(&bin, &data).unwrap();
    assert_eq!(link.read_link().unwrap(), home.join(ROOT).join("demo/bin/tool"));
    assert!(install(&bin, b"bad sum").is_err());
    assert!(install(&Binary { sha: None, ..bin }, b"bad archive").is_err());
    assert_eq!(fs::read_to_string(&link).unwrap(), "demo");
    let bare = Binary { url: "https://example.org/tool", cmd: "tool", sha: None };
    install(&bare, b"new").unwrap();
    assert_eq!(fs::read_to_string(&link).unwrap(), "new");
    save(&link, "real").unwrap();
    assert!(install(&bare, b"bad").is_err());
    assert_eq!(fs::read_to_string(&link).unwrap(), "real");
    fs::remove_file(&link).unwrap();
    symlink(home.join("source/bin/tool"), &link).unwrap();
    assert!(install(&bare, b"bad").is_err());
    assert_eq!(fs::read_to_string(home.join(ROOT).join("demo/tool")).unwrap(), "new");
    assert_eq!(fs::read_dir(home.join(ROOT)).unwrap().count(), 1);
    fs::remove_dir_all(home.join(ROOT).join("demo")).unwrap();
    fs::remove_file(&link).unwrap();
    symlink(home.join("gone/tool"), &link).unwrap();
    assert!(install(&bare, b"bad").is_err());
    fs::remove_file(&link).unwrap();
    symlink(home.join(ROOT).join("demo/tool"), &link).unwrap();
    install(&bare, b"again").unwrap();
    assert_eq!(fs::read_to_string(&link).unwrap(), "again");
}

#[cfg(target_os = "macos")]
#[test]
fn installs_a_zip_and_refuses_an_existing_app() {
    let dir = temp("app");
    let home = &dir.0;
    let cmd = "Demo.app/Contents/MacOS/demo";
    let bytes = archive(home, cmd, &["-c", "--format", "zip", "-f"]);
    let bin = Binary { url: "https://example.org/app.zip", cmd, sha: None };
    let install = || binary::install(home, "demo", &bin, "test", &bytes);
    assert_eq!(install().unwrap(), home.join("Applications/Demo.app"));
    assert!(install().is_err());
    assert_eq!(fs::read_dir(home.join(ROOT)).unwrap().count(), 0);
}
