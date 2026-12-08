use super::*;

#[test]
fn cursor_slug_matches_the_cursor_cli() {
    assert_eq!(cursor_slug("/Users/me/work/my_app"), "Users-me-work-my-app");
    assert_eq!(cursor_slug("/tmp/a--b/é x/"), "tmp-a-b-x");
}

fn seen(context: usize) -> Seen {
    Seen {
        old_name: "a/f".into(),
        new_name: "b/f".into(),
        path: "f".into(),
        text: None,
        context,
    }
}

#[test]
fn a_new_file_is_all_added_lines() {
    let (diff, added, removed) = unified(&seen(3), None, Some("x\ny\n"));
    assert_eq!(diff, "--- /dev/null\n+++ b/f\n@@ -0,0 +1,2 @@\n+x\n+y\n");
    assert_eq!((added, removed), (2, 0));
}

#[test]
fn a_change_keeps_context_and_git_line_numbers() {
    let old = "1\n2\n3\n4\n5\n6\n7\n8\n9\n";
    let new = "1\n2\n3\n4\nfive\n6\n7\n8\n9\n";
    let (diff, added, removed) = unified(&seen(3), Some(old), Some(new));
    assert_eq!(
        diff,
        "--- a/f\n+++ b/f\n@@ -2,7 +2,7 @@\n 2\n 3\n 4\n-5\n+five\n 6\n 7\n 8\n"
    );
    assert_eq!((added, removed), (1, 1));
}

#[test]
fn far_changes_get_two_hunks_and_near_ones_one() {
    let lines = |swap: &[(usize, &str)]| -> String {
        (1..=20)
            .map(|n| {
                swap.iter()
                    .find(|s| s.0 == n)
                    .map_or(format!("{n}\n"), |s| format!("{}\n", s.1))
            })
            .collect()
    };
    let old = lines(&[]);
    let far = lines(&[(2, "two"), (19, "nineteen")]);
    let (diff, ..) = unified(&seen(1), Some(&old), Some(&far));
    assert_eq!(diff.matches("@@ -").count(), 2);
    let near = lines(&[(5, "five"), (7, "seven")]);
    let (diff, ..) = unified(&seen(1), Some(&old), Some(&near));
    assert_eq!(diff.matches("@@ -").count(), 1);
}

#[test]
fn a_home_file_shows_no_context() {
    let (diff, ..) = unified(&seen(0), Some("a\nb\n"), Some("a\nb\nc\n"));
    assert_eq!(diff, "--- a/f\n+++ b/f\n@@ -2,0 +3 @@\n+c\n");
}

#[test]
fn mcp_env_and_headers_are_hidden() {
    let mut servers = json!({ "x": { "command": "run", "env": { "KEY": "secret" }, "headers": { "Auth": "t" } } });
    hide_secrets(&mut servers);
    assert_eq!(servers["x"]["env"]["KEY"], "(hidden)");
    assert_eq!(servers["x"]["headers"]["Auth"], "(hidden)");
    assert_eq!(servers["x"]["command"], "run");
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("whystack-preview-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join(".whystack")).unwrap();
    fs::write(dir.join(".whystack/config.toml"), "mode = \"design\"\n").unwrap();
    real(&dir)
}

fn line(path: &Path, text: Option<&str>) -> String {
    json!({ "path": path, "text": text }).to_string()
}

#[test]
fn preview_diffs_the_dry_run_and_writes_nothing() {
    let dir = scratch("diff");
    let lines = [
        line(
            &dir.join(".whystack/config.toml"),
            Some("mode = \"engineering\"\n"),
        ),
        line(
            &dir.join(".claude/settings.local.json"),
            Some("{\n  \"a\": 1\n}\n"),
        ),
        line(&dir.join("other.txt"), Some("x\n")),
    ]
    .join("\n");
    let out = preview(&dir, || Ok((lines, "whystack: messages".into()))).unwrap();
    let value: Value = serde_json::from_str(&out).unwrap();
    let changes = value["changes"].as_array().unwrap();
    assert_eq!(changes.len(), 2);
    assert_eq!(changes[0]["path"], ".whystack/config.toml");
    assert_eq!(changes[0]["status"], "changed");
    assert_eq!(
        changes[0]["diff"],
        "--- a/.whystack/config.toml\n+++ b/.whystack/config.toml\n@@ -1 +1 @@\n-mode = \"design\"\n+mode = \"engineering\"\n"
    );
    assert_eq!(
        (changes[0]["added"].as_u64(), changes[0]["removed"].as_u64()),
        (Some(1), Some(1))
    );
    assert_eq!(changes[1]["path"], ".claude/settings.local.json");
    assert_eq!(changes[1]["status"], "new");
    assert_eq!(value["output"], "whystack: messages");
    assert_eq!(
        fs::read_to_string(dir.join(".whystack/config.toml")).unwrap(),
        "mode = \"design\"\n"
    );
    assert!(!dir.join(".claude").exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn apply_stops_when_the_files_changed_after_the_preview() {
    let dir = scratch("stamp");
    let file = dir.join(".whystack/config.toml");
    let lines = line(&file, Some("mode = \"engineering\"\n"));
    let out = preview(&dir, || Ok((lines.clone(), String::new()))).unwrap();
    let seen = serde_json::from_str::<Value>(&out).unwrap()["stamp"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(seen.len(), 16);
    assert_eq!(
        same_as_preview(&dir, &seen, || Ok((lines.clone(), String::new()))),
        Ok(true)
    );
    fs::write(&file, "mode = \"design\"\nmodel = \"opus\"\n").unwrap();
    assert_eq!(
        same_as_preview(&dir, &seen, || Ok((lines.clone(), String::new()))),
        Ok(false)
    );
    let other = line(&file, Some("mode = \"marketing\"\n"));
    fs::write(&file, "mode = \"design\"\n").unwrap();
    assert_eq!(
        same_as_preview(&dir, &seen, || Ok((other, String::new()))),
        Ok(false)
    );
    assert!(same_as_preview(&dir, &seen, || Err("no mode named x".into())).is_err());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn preview_hides_each_secret_of_the_dry_run() {
    let dir = scratch("secret");
    let lines = [
        line(
            &dir.join(".codex/config.toml"),
            Some("[mcp_servers.x]\ncommand = \"run\"\nenv = { KEY = \"s3cret\" }\nhttp_headers.Auth = \"t0ken\"\n\n[mcp_servers.x.env_http_headers]\nA = \"B4\"\n"),
        ),
        line(
            &dir.join(".claude/settings.local.json"),
            Some("{\n  \"env\": {\n    \"KEY\": \"s3cret\"\n  },\n  \"headers\": {\"A\": \"t0ken\"}\n}\n"),
        ),
    ]
    .join("\n");
    let out = preview(&dir, || Ok((lines, String::new()))).unwrap();
    let value: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(value["changes"].as_array().unwrap().len(), 2);
    for secret in ["s3cret", "t0ken", "B4"] {
        assert!(!out.contains(secret), "the preview shows {secret}");
    }
    assert!(out.contains("(hidden)"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn apply_says_when_its_change_is_not_the_change_of_the_preview() {
    let dir = scratch("differs");
    let file = dir.join(".whystack/config.toml");
    let out = preview(&dir, || {
        Ok((line(&file, Some("mode = \"engineering\"\n")), String::new()))
    })
    .unwrap();
    let seen = serde_json::from_str::<Value>(&out).unwrap()["stamp"]
        .as_str()
        .unwrap()
        .to_string();
    let run = |text: &'static str| {
        let file = file.clone();
        move || {
            fs::write(&file, text).unwrap();
            Ok(json!({ "ok": true, "output": "" }).to_string())
        }
    };
    let same: Value =
        serde_json::from_str(&record(&dir, Some(&seen), run("mode = \"engineering\"\n")).unwrap())
            .unwrap();
    assert_eq!(same["differs"], Value::Null);
    fs::write(&file, "mode = \"design\"\n").unwrap();
    let other: Value = serde_json::from_str(
        &record(&dir, Some(&seen), run("mode = \"engineering\"\nx = 1\n")).unwrap(),
    )
    .unwrap();
    assert_eq!(other["differs"], true);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_secret_on_one_line_hides_the_line() {
    let json = "{\"mcpServers\":{\"p\":{\"command\":\"x\",\"env\":{\"K\":\"s3cret\"}}}}\n";
    assert_eq!(
        hide_json(json),
        "(hidden: an env or header value is on this line)\n"
    );
    let nested = "  \"p\": { \"headers\": { \"A\": \"t0ken\" } },\n";
    assert!(!hide_json(nested).contains("t0ken"));
    let toml = "[mcp_servers]\np = { command = \"x\", env = { K = \"s3cret\" } }\nmcp_servers.q.http_headers.A = \"t0ken\"\n";
    let hidden = hide_toml(toml);
    assert!(
        !hidden.contains("s3cret") && !hidden.contains("t0ken"),
        "{hidden}"
    );
    let plain = "{\n  \"environment\": \"prod\",\n  \"envoy\": 1\n}\n";
    assert_eq!(hide_json(plain), plain);
}

#[test]
fn preview_shows_a_file_that_goes_away() {
    let dir = scratch("gone");
    let lines = line(&dir.join(".whystack/config.toml"), None);
    let value: Value =
        serde_json::from_str(&preview(&dir, || Ok((lines, String::new()))).unwrap()).unwrap();
    assert_eq!(value["changes"][0]["status"], "deleted");
    assert_eq!(value["changes"][0]["removed"], 1);
    assert!(dir.join(".whystack/config.toml").is_file());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn preview_with_no_change_and_a_failed_run() {
    let dir = scratch("none");
    let value: Value =
        serde_json::from_str(&preview(&dir, || Ok((String::new(), String::new()))).unwrap())
            .unwrap();
    assert_eq!(value["changes"], json!([]));
    assert_eq!(
        preview(&dir, || Err("needs --yes".into())),
        Err("needs --yes".to_string())
    );
    assert!(preview(&dir, || Ok(("not json".into(), String::new()))).is_err());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn real_path_of_a_file_that_is_not_there_yet() {
    let dir = scratch("real");
    assert_eq!(
        real(&dir.join("new/folder/file")),
        dir.join("new/folder/file")
    );
    #[cfg(unix)]
    {
        let link = dir.with_extension("link");
        let _ = fs::remove_file(&link);
        std::os::unix::fs::symlink(&dir, &link).unwrap();
        assert_eq!(
            real(&link.join(".codex/config.toml")),
            dir.join(".codex/config.toml")
        );
        let _ = fs::remove_file(&link);
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn codex_and_claude_secrets_are_hidden_line_by_line() {
    let toml = "[mcp_servers.x]\ncommand = \"run\"\nenv = { KEY = \"s\" }\nhttp_headers.Auth = \"t\"\n\n\
        [mcp_servers.x.env_http_headers]\nA = \"B\"\n[other]\nenv = \"keep\"\n";
    assert_eq!(
        hide_in_text(".codex/config.toml", toml),
        "[mcp_servers.x]\ncommand = \"run\"\nenv = { (hidden) }\nhttp_headers.Auth = \"(hidden)\"\n\n\
        [mcp_servers.x.env_http_headers]\nA = \"(hidden)\"\n[other]\nenv = \"keep\"\n"
    );
    let json = "{\n  \"env\": {\n    \"KEY\": \"s\",\n    \"B\": \"t\"\n  },\n  \"model\": \"x\",\n  \"headers\": {\"A\": \"b\"}\n}\n";
    assert_eq!(
        hide_in_text("settings.local.json", json),
        "{\n  \"env\": {\n    \"KEY\": \"(hidden)\",\n    \"B\": \"(hidden)\"\n  },\n  \"model\": \"x\",\n  \"headers\": { (hidden) }\n}\n"
    );
}

fn file(path: &str, text: Option<&str>) -> Seen {
    Seen {
        old_name: format!("a/{path}"),
        new_name: format!("b/{path}"),
        path: path.into(),
        text: text.map(str::to_string),
        context: 0,
    }
}

#[test]
fn changes_pair_files_by_path_and_skip_a_newline_change() {
    let before = [file("a", Some("x\n")), file("c", Some("y"))];
    let after = [
        file("a", Some("x")),
        file("b", Some("new\n")),
        file("c", Some("z")),
    ];
    let found = changes(&before, &after);
    let paths: Vec<&str> = found
        .iter()
        .map(|c| c["path"].as_str().unwrap_or(""))
        .collect();
    assert_eq!(paths, ["c", "b"]);
    assert_eq!(found[1]["status"], "new");
}

#[test]
fn long_file_with_one_change_stays_small_and_fast() {
    let old: Vec<String> = (0..50_000).map(|i| format!("line {i}")).collect();
    let mut new = old.clone();
    new[25_000] = "changed".into();
    let (old, new) = (old.join("\n"), new.join("\n"));
    let seen = Seen {
        old_name: "a".into(),
        new_name: "b".into(),
        path: "p".into(),
        text: None,
        context: CONTEXT,
    };
    let start = std::time::Instant::now();
    let (diff, added, removed) = unified(&seen, Some(&old), Some(&new));
    assert!(start.elapsed().as_millis() < 500);
    assert_eq!((added, removed), (1, 1));
    assert!(diff.contains("@@ -24998,7 +24998,7 @@"));
    assert_eq!(diff.lines().count(), 2 + 1 + 3 + 2 + 3);
}
