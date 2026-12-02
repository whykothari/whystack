use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use whystack_core::runner::{self, Spec};
use whystack_core::stack::rules::{Stack, names_in};

fn app() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn stack_root() -> Option<PathBuf> {
    let root = std::fs::canonicalize(app().join("../stack")).ok()?;
    root.join("roles").is_dir().then_some(root)
}

fn ready() -> Option<Stack> {
    let Some(root) = stack_root() else {
        eprintln!("compare: no stack/ in this clone, so the compare test is skipped");
        return None;
    };
    for tool in ["jq", "python3", "chezmoi"] {
        if runner::find(tool).is_none() {
            eprintln!("compare: {tool} is missing, so the compare test is skipped");
            return None;
        }
    }
    let probe = bash(&["rule", "want_deps"]);
    if probe.is_none() {
        eprintln!("compare: app/bin/whystack cannot run here, so the compare test is skipped");
        return None;
    }
    Stack::load(&root).ok()
}

fn bash(args: &[&str]) -> Option<String> {
    let out = runner::run(
        Spec::new(app().join("bin/whystack"))
            .args(args)
            .with_stderr(),
    )
    .ok()?;
    out.ok.then_some(out.stdout)
}

fn json(text: &str) -> Value {
    serde_json::from_str(text.trim()).unwrap_or_else(|e| panic!("bash gave no JSON: {e}: {text}"))
}

fn lines(text: &str) -> Vec<String> {
    text.lines()
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect()
}

fn configs(stack: &Stack) -> Vec<String> {
    let mut out = Vec::new();
    for role in stack.roles() {
        let dir = stack.root.join(format!("roles/{role}/config"));
        for name in names_in(&dir) {
            if let Some(n) = name.strip_suffix(".toml") {
                out.push(n.to_string());
            }
        }
    }
    out
}

#[test]
fn stack_rules_match_the_bash_cli() {
    let Some(stack) = ready() else {
        return;
    };
    assert_eq!(
        json(&bash(&["rule", "want_deps"]).unwrap()),
        stack.want_deps().unwrap()
    );
    for harness in ["claude", "codex"] {
        let want = json(&bash(&["rule", "stack_prefs", harness]).unwrap());
        assert_eq!(
            want,
            stack.stack_prefs(harness).unwrap(),
            "stack_prefs {harness}"
        );
    }
    let skills: BTreeSet<String> = lines(&bash(&["rule", "all_skills"]).unwrap())
        .into_iter()
        .collect();
    let ours: BTreeSet<String> = stack
        .all_skills()
        .iter()
        .map(|p| p.strip_prefix(&stack.root).unwrap().display().to_string())
        .collect();
    assert_eq!(skills, ours);
    for role in stack.roles() {
        let tools = bash(&["rule", "role_tools", &role]).unwrap();
        assert_eq!(
            tools
                .split_whitespace()
                .map(str::to_string)
                .collect::<Vec<_>>(),
            stack.role_tools(std::slice::from_ref(&role)),
            "role_tools {role}"
        );
        if stack.root.join(format!("roles/{role}/mcp.json")).is_file() {
            assert_eq!(
                json(&bash(&["rule", "role_mcp", &role]).unwrap()),
                stack.role_mcp(&role, None).unwrap(),
                "role_mcp {role}"
            );
        }
    }
    for name in configs(&stack) {
        assert_eq!(
            lines(&bash(&["rule", "mode_plugins", &name]).unwrap()),
            stack.mode_plugins(&name).unwrap(),
            "mode_plugins {name}"
        );
        let config = stack.role_config(&name, None).unwrap();
        assert_eq!(
            json(&bash(&["rule", "role_config", &name]).unwrap()),
            config,
            "role_config {name}"
        );
        assert_eq!(
            json(&bash(&["rule", "role_pick", &name]).unwrap()),
            stack.role_pick(&name, &config, None).unwrap(),
            "role_pick {name}"
        );
    }
    let check = runner::run(
        Spec::new(app().join("bin/whystack"))
            .arg("check")
            .with_stderr(),
    )
    .unwrap();
    let theirs: BTreeSet<String> = check
        .all()
        .lines()
        .filter_map(|l| l.strip_prefix("whystack: "))
        .map(str::to_string)
        .collect();
    let mut ours: BTreeSet<String> = stack.check().into_iter().collect();
    if ours.is_empty() {
        ours.insert(whystack_core::stack::rules::PASS.to_string());
    }
    assert_eq!(theirs, ours, "check");
}
