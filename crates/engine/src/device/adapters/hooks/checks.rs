use super::*;
use std::os::unix::fs::PermissionsExt;

const CLAUDE: &[&str] = &[
    "Setup",
    "Interrupt",
    "SessionStart",
    "InstructionsLoaded",
    "UserPromptSubmit",
    "UserPromptExpansion",
    "PreSkillShellCommand",
    "MessageDisplay",
    "PreToolUse",
    "PermissionRequest",
    "PostToolUse",
    "PostToolUseFailure",
    "PostToolBatch",
    "PermissionDenied",
    "Notification",
    "SubagentStart",
    "SubagentStop",
    "TaskCreated",
    "TaskCompleted",
    "Stop",
    "StopFailure",
    "TeammateIdle",
    "ConfigChange",
    "CwdChanged",
    "DirectoryAdded",
    "FileChanged",
    "WorktreeCreate",
    "WorktreeRemove",
    "PreCompact",
    "PostCompact",
    "PreModelSwitch",
    "PostModelSwitch",
    "SessionEnd",
    "Elicitation",
    "ElicitationResult",
];
const CODEX: &[&str] = &[
    "PreToolUse",
    "PermissionRequest",
    "PostToolUse",
    "PreCompact",
    "PostCompact",
    "PreModelRequest",
    "PostModelRequest",
    "SessionStart",
    "SessionEnd",
    "UserPromptSubmit",
    "SubagentStart",
    "SubagentStop",
    "Stop",
    "Interrupt",
];

pub(super) fn check(item: &mut Value, key: &str, ok: bool, text: String) {
    let problems = item["problems"].as_array_mut().unwrap();
    let problem = json!({"check":key,"ok":ok,"text":text});
    if !problems.contains(&problem) {
        problems.push(problem);
    }
}

fn valid(pattern: &str) -> bool {
    let mut open = Vec::new();
    let mut escape = false;
    for c in pattern.chars() {
        match (escape, c) {
            (true, _) => escape = false,
            (false, '\\') => escape = true,
            (false, '(' | '[' | '{') => open.push(c),
            (false, ')') if open.pop() != Some('(') => return false,
            (false, ']') if open.pop() != Some('[') => return false,
            (false, '}') if open.pop() != Some('{') => return false,
            _ => {}
        }
    }
    open.is_empty() && !escape && !pattern.split('|').any(str::is_empty) || matches!(pattern, "" | "*")
}

pub(super) fn record(item: &mut Value, agent: &str, entry: &Entry, state: &str) {
    let rank = |s: &str| match s {
        "not trusted" => 3,
        "runs" => 2,
        "off" => 1,
        _ => 0,
    };
    if item["agents"][agent].as_str().is_none_or(|prior| rank(state) > rank(prior)) {
        item["agents"][agent] = json!(state);
    }
    let event = entry.event();
    let ok = knows(agent, event);
    check(item, "event", ok, format!("{agent} {} {event}", if ok { "supports" } else { "does not support" }));
}

pub(super) fn finish(item: &mut Value, connected: &[String], disabled: bool) {
    let mut states = json!({});
    for id in connected {
        let agent = id.as_str();
        let state = item["agents"][agent]
            .as_str()
            .unwrap_or(if save::AGENTS.contains(&agents::canonical(agent)) { "not set" } else { "not supported" })
            .to_owned();
        states[agent] = json!(state);
        let name = connected_agents::name_of(agent);
        if state == "not supported" {
            item["reasons"][agent] = json!(format!("{name} has no command hooks"));
            continue;
        }
        let missing: Vec<_> = item["entries"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|e| e["event"].as_str())
            .filter(|event| !knows(agent, event))
            .collect();
        if let Some(event) = missing.first() {
            item["reasons"][agent] = json!(format!("{name} does not support {event}"));
        }
        let runs = state == "runs" || state.starts_with("runs through");
        let mut notes = compatibility::sharing(agent, connected);
        for (key, text) in compatibility::limits(item, agent) {
            if runs {
                check(item, key, false, text.clone());
            }
            notes.push(text);
        }
        if !notes.is_empty() {
            item["notes"][agent] = json!(notes);
        }
        if agent == "claude" && state != "not set" {
            check(item, "disableAllHooks", !disabled, format!("Claude disableAllHooks is {disabled}"));
        }
    }
    item["agents"] = states;
    for entry in item["entries"].as_array().unwrap().clone() {
        if let Some(pattern) = entry["matcher"].as_str() {
            let ok = valid(pattern);
            check(item, "matcher", ok, format!("Matcher {pattern} is {}", if ok { "valid" } else { "invalid" }));
        }
    }
}

pub(super) fn exits_two(item: &Value) -> bool {
    let blocks = |text: &str| {
        text.lines().any(|line| {
            let line = line.split('#').next().unwrap_or_default();
            let tokens: Vec<_> =
                line.split(|c: char| !c.is_alphanumeric() && c != '_').filter(|s| !s.is_empty()).collect();
            tokens.windows(2).any(|pair| matches!(pair[0], "exit" | "SystemExit" | "exitCode") && pair[1] == "2")
        })
    };
    item["entries"].as_array().into_iter().flatten().any(|e| e["command"].as_str().is_some_and(blocks))
        || item["scripts"].as_array().into_iter().flatten().any(|s| s["text"].as_str().is_some_and(blocks))
}

fn words(command: &str) -> Vec<String> {
    let outer = split(command);
    let shell = outer.first().and_then(|s| Path::new(s).file_name()?.to_str());
    match outer.as_slice() {
        [_, flag, inner, ..] if flag == "-c" && matches!(shell, Some("sh" | "bash" | "zsh")) => split(inner),
        _ => outer,
    }
}

fn split(command: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quote = None;
    let mut escape = false;
    for c in command.chars() {
        if escape {
            word.push(c);
            escape = false;
        } else if c == '\\' && quote != Some('\'') {
            escape = true;
        } else if quote == Some(c) {
            quote = None;
        } else if quote.is_none() && matches!(c, '\'' | '"') {
            quote = Some(c);
        } else if quote.is_none() && c.is_whitespace() {
            if !word.is_empty() {
                words.push(std::mem::take(&mut word));
            }
        } else {
            word.push(c);
        }
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
}

fn candidate(words: &[String]) -> Option<&str> {
    let mut path = None;
    for word in words {
        if matches!(word.as_str(), "-c" | "-e" | "|" | "||" | "&&" | ";") {
            break;
        }
        if word.starts_with('-') || word.contains(['=', '<', '>']) || word.contains("://") {
            continue;
        }
        if matches!(
            Path::new(word).extension().and_then(|s| s.to_str()),
            Some(
                "py" | "sh"
                    | "bash"
                    | "zsh"
                    | "rb"
                    | "js"
                    | "mjs"
                    | "cjs"
                    | "ts"
                    | "pl"
                    | "fish"
                    | "ps1"
                    | "lua"
                    | "swift"
            )
        ) {
            return Some(word);
        }
        if word.contains('/') && path.is_none() {
            path = Some(word.as_str());
        }
    }
    path
}

pub(super) fn name(command: &str) -> String {
    let words = words(command);
    candidate(&words)
        .and_then(|s| Path::new(s).file_name()?.to_str())
        .or_else(|| words.first().map(String::as_str))
        .unwrap_or_default()
        .to_owned()
}

pub(super) const MAX_SCRIPT: u64 = 256 * 1024;

pub(super) fn program(command: &str) -> Option<String> {
    let words = words(command);
    if candidate(&words).is_some() { None } else { words.into_iter().next() }
}

fn knows(agent: &str, event: &str) -> bool {
    match agent {
        "claude" => CLAUDE.contains(&event),
        "codex" => CODEX.contains(&event),
        _ => agents::get(agent).is_some_and(|a| a.event(event).is_some()),
    }
}

pub(super) fn supported(entries: &Value, agent: &str) -> Value {
    let runs = |e: &&Value| {
        e["event"].as_str().is_some_and(|event| knows(agent, event))
            && (agents::get(agent).is_none() || e["command"].is_string())
    };
    entries.as_array().into_iter().flatten().filter(runs).cloned().collect()
}

pub(super) fn plugin_files(command: &str) -> Vec<String> {
    let root = |word: &String| {
        let rest = word.strip_prefix("${CLAUDE_PLUGIN_ROOT}/").or_else(|| word.strip_prefix("${PLUGIN_ROOT}/"))?;
        (!rest.split('/').any(|part| part == "..")).then(|| rest.to_owned())
    };
    words(command).iter().filter_map(root).collect()
}

pub(super) fn script(
    item: &mut Value,
    entry: &Entry,
    home: &Path,
    stack: Option<&Path>,
    project: Option<&Path>,
    plugin: Option<&Path>,
) {
    let words = words(entry.command());
    let Some(word) = candidate(&words) else {
        return;
    };
    let path = if let Some(rest) = word.strip_prefix("~/") {
        home.join(rest)
    } else if let Some(rest) =
        word.strip_prefix("${CLAUDE_PLUGIN_ROOT}/").or_else(|| word.strip_prefix("${PLUGIN_ROOT}/"))
    {
        let Some(root) = plugin else {
            return;
        };
        root.join(rest)
    } else if Path::new(word).is_absolute() {
        PathBuf::from(word)
    } else if let Some(root) = project.or(plugin).or(stack.filter(|_| item["source"] == "stack")) {
        root.join(word.strip_prefix("./").unwrap_or(word))
    } else {
        return;
    };
    let ok = path.is_file();
    check(item, "script", ok, format!("{} {}", find_stack::short(&path), if ok { "exists" } else { "is missing" }));
    let direct = words.iter().find(|w| !w.contains('=')).is_some_and(|w| w == word);
    if ok && direct && path.metadata().is_ok_and(|m| m.permissions().mode() & 0o111 == 0) {
        check(item, "permission", false, format!("{} has no permission to run", find_stack::short(&path)));
    }
    let installed_copy = plugin.is_some_and(|root| !stack.is_some_and(|s| root.starts_with(s)));
    if item["source"] == "plugin" || installed_copy {
        return;
    }
    let scripts = item["scripts"].as_array_mut().unwrap();
    if !scripts.iter().any(|s| s["path"] == json!(path)) {
        let small = path.metadata().is_ok_and(|m| m.len() <= MAX_SCRIPT);
        let text = if ok && small { fs::read_to_string(&path).ok() } else { None };
        scripts.push(json!({"path":path,"where":find_stack::short(&path),"exists":ok,"text":text}));
    }
}
