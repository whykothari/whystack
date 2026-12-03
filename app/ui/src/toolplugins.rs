use crate::providers::{find_bin, run_capped_all};
use crate::setup::{home, root, short};
use serde_json::{Map, Value, json};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const LIMIT: Duration = Duration::from_secs(90);
const MARKETPLACE: &str = ".claude-plugin/marketplace.json";
pub const AGENTS: [&str; 2] = ["claude", "codex"];

pub struct Market {
    pub name: String,
    pub tools: Vec<String>,
}

pub fn market() -> Result<Market, String> {
    let stack = root()?;
    let text = fs::read_to_string(stack.join(MARKETPLACE))
        .map_err(|e| format!("cannot read the marketplace: {e}"))?;
    let value: Value = serde_json::from_str(&text)
        .map_err(|e| format!("the marketplace is not valid JSON: {e}"))?;
    let name = value["name"]
        .as_str()
        .ok_or("the marketplace has no name")?
        .to_string();
    let tools = value["plugins"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| plugin_type(&stack, p) == "tool")
        .filter_map(|p| p["name"].as_str().map(str::to_string))
        .collect();
    Ok(Market { name, tools })
}

pub const PLUGIN_TYPES: [&str; 3] = ["role", "tool", "mod"];

pub fn plugin_type(stack: &Path, entry: &Value) -> String {
    let source = entry["source"]
        .as_str()
        .or_else(|| entry["source"]["path"].as_str())
        .unwrap_or("")
        .trim_start_matches("./");
    let dir = stack.join(source);
    for file in ["plugin.json", ".claude-plugin/plugin.json"] {
        let value = read_json(&dir.join(file));
        if let Some(kind) = value["extensions"]["com.whykothari.whystack"]["plugin-type"].as_str()
            && PLUGIN_TYPES.contains(&kind)
        {
            return kind.to_string();
        }
    }
    match source.split('/').next() {
        Some("roles") => "role",
        Some("tools") => "tool",
        Some("mods") => "mod",
        _ => "",
    }
    .to_string()
}

fn read_json(path: &Path) -> Value {
    fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null)
}

fn read_toml(path: &Path) -> Value {
    fs::read_to_string(path)
        .ok()
        .and_then(|t| toml::from_str::<Value>(&t).ok())
        .unwrap_or(Value::Null)
}

fn same_dir(a: &str, b: &Path) -> bool {
    let a = Path::new(a);
    a == b || a.canonicalize().ok().as_deref() == b.canonicalize().ok().as_deref()
}

fn market_state(path: Option<&str>, repo: &Path) -> &'static str {
    match path {
        None => "missing",
        Some(p) if same_dir(p, repo) => "ok",
        Some(_) => "other",
    }
}

struct Agent {
    market: &'static str,
    added: HashSet<String>,
    every: Map<String, Value>,
}

fn claude_home(home: &Path) -> PathBuf {
    home.join(".claude")
}

fn codex_config(home: &Path) -> PathBuf {
    home.join(".codex/config.toml")
}

fn read_claude(home: &Path, m: &Market, repo: &Path) -> Agent {
    let dir = claude_home(home);
    let known = read_json(&dir.join("plugins/known_marketplaces.json"));
    let entry = &known[&m.name];
    let path = entry["source"]["path"]
        .as_str()
        .or_else(|| entry["installLocation"].as_str());
    let installed = read_json(&dir.join("plugins/installed_plugins.json"));
    let added = installed["plugins"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, list)| {
            list.as_array()
                .into_iter()
                .flatten()
                .any(|i| i["scope"] == "user")
        })
        .map(|(id, _)| id.clone())
        .collect();
    let every = read_json(&dir.join("settings.json"))["enabledPlugins"]
        .as_object()
        .cloned()
        .unwrap_or_default();
    Agent {
        market: market_state(path, repo),
        added,
        every,
    }
}

fn read_codex(home: &Path, m: &Market, repo: &Path) -> Agent {
    let config = read_toml(&codex_config(home));
    let path = config["marketplaces"][&m.name]["source"].as_str();
    let mut added = HashSet::new();
    let mut every = Map::new();
    for (id, table) in config["plugins"].as_object().into_iter().flatten() {
        let name = id.split('@').next().unwrap_or_default();
        if home
            .join(".codex/plugins/cache")
            .join(&m.name)
            .join(name)
            .is_dir()
        {
            added.insert(id.clone());
        }
        every.insert(id.clone(), json!(table["enabled"] != false));
    }
    Agent {
        market: market_state(path, repo),
        added,
        every,
    }
}

pub fn added_tools(agent: &str) -> HashSet<String> {
    tools_where(agent, false)
}

pub fn enabled_tools(agent: &str) -> HashSet<String> {
    tools_where(agent, true)
}

fn tools_where(agent: &str, enabled: bool) -> HashSet<String> {
    let (Some(home), Ok(m), Ok(repo)) = (home(), market(), root()) else {
        return HashSet::new();
    };
    let state = if agent == "claude" {
        read_claude(&home, &m, &repo)
    } else {
        read_codex(&home, &m, &repo)
    };
    let suffix = format!("@{}", m.name);
    m.tools
        .into_iter()
        .filter(|t| {
            let id = format!("{t}{suffix}");
            state.added.contains(&id) && (!enabled || state.every.get(&id) != Some(&json!(false)))
        })
        .collect()
}

fn project_value(agent: &str, dir: &Path, id: &str) -> Value {
    if agent == "claude" {
        for file in ["settings.local.json", "settings.json"] {
            let value = &read_json(&dir.join(".claude").join(file))["enabledPlugins"][id];
            if value.is_boolean() {
                return value.clone();
            }
        }
        Value::Null
    } else {
        let value = &read_toml(&dir.join(".codex/config.toml"))["plugins"][id]["enabled"];
        if value.is_boolean() {
            value.clone()
        } else {
            Value::Null
        }
    }
}

fn codex_tracked(dir: &Path) -> bool {
    Command::new("git")
        .args(["ls-files", ".codex/config.toml"])
        .current_dir(dir)
        .output()
        .is_ok_and(|o| !o.stdout.is_empty())
}

fn codex_trusted(home: &Path, dir: &Path) -> bool {
    let config = read_toml(&codex_config(home));
    config["projects"][dir.to_string_lossy().as_ref()]["trust_level"] == "trusted"
}

fn resolve(dir: &str) -> Result<Option<PathBuf>, String> {
    if dir == "~" || dir.is_empty() {
        Ok(None)
    } else {
        crate::workspace::allowed(dir).map(Some)
    }
}

pub fn status_json(dir: &str) -> Result<String, String> {
    let project = resolve(dir)?;
    let home = home().ok_or("cannot find your home folder")?;
    let m = market()?;
    let repo = root()?;
    let mut agents = Map::new();
    let mut states = Vec::new();
    for agent in AGENTS {
        let found = find_bin(agent).is_some() && crate::connected::usable(agent);
        let state = if agent == "claude" {
            read_claude(&home, &m, &repo)
        } else {
            read_codex(&home, &m, &repo)
        };
        let mut info = json!({ "found": found, "market": state.market });
        if let (Some(dir), "codex") = (&project, agent) {
            info["trusted"] = json!(codex_trusted(&home, dir));
            info["tracked"] = json!(codex_tracked(dir));
        }
        agents.insert(agent.to_string(), info);
        states.push((agent, state));
    }
    let tools: Vec<Value> = m
        .tools
        .iter()
        .map(|tool| {
            let id = format!("{tool}@{}", m.name);
            let mut row = json!({ "name": tool });
            for (agent, state) in &states {
                let mut cell = json!({
                    "added": state.added.contains(&id),
                    "every": state.every.get(&id) == Some(&json!(true)),
                });
                if let Some(dir) = &project {
                    cell["project"] = project_value(agent, dir, &id);
                }
                row[*agent] = cell;
            }
            row
        })
        .collect();
    let ours = format!("@{}", m.name);
    let mut outside: std::collections::BTreeMap<String, Value> = std::collections::BTreeMap::new();
    for (agent, state) in &states {
        let ids: Vec<&String> = if *agent == "claude" {
            state.added.iter().collect()
        } else {
            state.every.keys().collect()
        };
        for id in ids
            .into_iter()
            .filter(|id| id.contains('@') && !id.ends_with(&ours))
        {
            outside
                .entry(id.clone())
                .or_insert_with(|| json!({ "id": id }))[*agent] = json!(true);
        }
    }
    Ok(json!({
        "marketplace": m.name,
        "dir": project.as_deref().map(short),
        "agents": agents,
        "tools": tools,
        "outside": outside.into_values().collect::<Vec<_>>(),
    })
    .to_string())
}

fn run(agent: &str, dir: &Path, args: &[&str]) -> Result<(), String> {
    crate::connected::require(agent)?;
    let bin =
        find_bin(agent).ok_or_else(|| format!("cannot find the {agent} CLI on this computer"))?;
    let mut command = Command::new(bin);
    command.current_dir(dir).args(args);
    let (ok, text) = run_capped_all(&mut command, LIMIT)?;
    if ok {
        return Ok(());
    }
    let last = text
        .lines()
        .rev()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with("WARNING"))
        .unwrap_or("no output");
    let last: String = last.chars().take(300).collect();
    Err(format!("{agent} {} failed: {last}", args.join(" ")))
}

fn ensure_market(agent: &str, home: &Path, m: &Market, repo: &Path) -> Result<(), String> {
    let state = if agent == "claude" {
        read_claude(home, m, repo).market
    } else {
        read_codex(home, m, repo).market
    };
    match state {
        "ok" => Ok(()),
        "other" => Err(format!(
            "{agent} has a marketplace named {} from another folder; remove it first",
            m.name
        )),
        _ => {
            let path = repo.to_string_lossy();
            run(agent, home, &["plugin", "marketplace", "add", &path])
        }
    }
}

pub(crate) fn read_config(path: &Path) -> Result<String, String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(format!("cannot read {}: {e}", short(path))),
    }
}

pub(crate) fn header_of(line: &str) -> Option<Vec<String>> {
    let rest = line.trim_start().strip_prefix('[')?;
    if rest.starts_with('[') {
        return None;
    }
    let mut keys = Vec::new();
    let mut key = String::new();
    let mut chars = rest.chars();
    let mut quoted = false;
    loop {
        let c = chars.next()?;
        match c {
            '"' | '\'' => {
                if quoted || !key.trim().is_empty() {
                    return None;
                }
                let mut escaped = false;
                loop {
                    let q = chars.next()?;
                    if c == '"' && !escaped && q == '\\' {
                        escaped = true;
                        continue;
                    }
                    if q == c && !escaped {
                        break;
                    }
                    if escaped && !matches!(q, '"' | '\\') {
                        return None;
                    }
                    escaped = false;
                    key.push(q);
                }
                quoted = true;
            }
            '.' | ']' => {
                let k = if quoted {
                    key.clone()
                } else {
                    key.trim().to_string()
                };
                let bare = k
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
                if k.is_empty() && !quoted || !quoted && !bare {
                    return None;
                }
                keys.push(k);
                key.clear();
                quoted = false;
                if c == ']' {
                    break;
                }
            }
            c if quoted => {
                if !c.is_whitespace() {
                    return None;
                }
            }
            c => key.push(c),
        }
    }
    let tail = chars.as_str().trim_start();
    if !(tail.is_empty() || tail.starts_with('#')) {
        return None;
    }
    Some(keys)
}

fn quoted(key: &str) -> Result<String, String> {
    if key.contains(['"', '\\', '\n']) {
        return Err(format!("the page cannot write the key {key}"));
    }
    Ok(format!("\"{key}\""))
}

fn set_line(text: &str, header: &str, key: &str, value: Option<&str>) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let head = format!("[{header}]");
    let want = header_of(&head);
    let Some(start) = lines.iter().position(|l| header_of(l) == want) else {
        let Some(value) = value else {
            return text.to_string();
        };
        let mut out = text.trim_end().to_string();
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        out.push_str(&format!("{head}\n{key} = {value}\n"));
        return out;
    };
    let end = lines[start + 1..]
        .iter()
        .position(|l| l.trim_start().starts_with('['))
        .map_or(lines.len(), |i| start + 1 + i);
    let is_key = |l: &str| {
        l.trim_start()
            .strip_prefix(key)
            .is_some_and(|rest| rest.trim_start().starts_with('='))
    };
    let at = (start + 1..end).find(|&i| is_key(&lines[i]));
    match (at, value) {
        (Some(i), Some(v)) => lines[i] = format!("{key} = {v}"),
        (None, Some(v)) => lines.insert(start + 1, format!("{key} = {v}")),
        (Some(i), None) => {
            lines.remove(i);
            let end = end - 1;
            let empty = lines[start + 1..end].iter().all(|l| {
                let t = l.trim();
                t.is_empty() || t.starts_with('#')
            });
            if empty {
                lines.drain(start..end);
                let blank = |l: Option<&String>| l.is_none_or(|l| l.trim().is_empty());
                if start > 0 && blank(lines.get(start - 1)) && blank(lines.get(start)) {
                    lines.remove(start - 1);
                }
            }
        }
        (None, None) => {}
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

static CONFIG: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub(crate) fn config_lock() -> std::sync::MutexGuard<'static, ()> {
    CONFIG.lock().unwrap_or_else(|p| p.into_inner())
}

pub(crate) fn edit_toml(
    path: &Path,
    table: &str,
    name: &str,
    key: &str,
    value: Option<Value>,
) -> Result<(), String> {
    let _lock = config_lock();
    edit_toml_locked(path, table, name, key, value)
}

pub(crate) fn edit_toml_locked(
    path: &Path,
    table: &str,
    name: &str,
    key: &str,
    value: Option<Value>,
) -> Result<(), String> {
    let old = read_config(path)?;
    let bare = format!("{table}.{name}");
    let is_bare = name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    let keys: Vec<String> = table.split('.').chain([name]).map(str::to_string).collect();
    let header = if is_bare && old.lines().any(|l| header_of(l).as_ref() == Some(&keys)) {
        bare
    } else {
        format!("{table}.{}", quoted(name)?)
    };
    let literal = value.as_ref().map(Value::to_string);
    let new = set_line(&old, &header, key, literal.as_deref());
    let parsed: Value =
        toml::from_str(&new).map_err(|e| format!("the edit would break {}: {e}", short(path)))?;
    let got = &parsed[table][name][key];
    let want = value.unwrap_or(Value::Null);
    if *got != want {
        return Err(format!("the page could not set {key} in {}", short(path)));
    }
    if new == old {
        return Ok(());
    }
    let dir = path.parent().ok_or("the file has no folder")?;
    fs::create_dir_all(dir).map_err(|e| format!("cannot make {}: {e}", short(dir)))?;
    let mode = (!path.exists()).then_some(0o600);
    crate::atomic::write(path, &new, mode).map_err(|e| format!("cannot save {}: {e}", short(path)))
}

fn clear_claude_project(dir: &Path, id: &str) -> Result<(), String> {
    let path = dir.join(".claude/settings.local.json");
    let Ok(text) = fs::read_to_string(&path) else {
        return Ok(());
    };
    let mut value: Value = serde_json::from_str(&text)
        .map_err(|e| format!("{} is not valid JSON: {e}", short(&path)))?;
    let Some(plugins) = value["enabledPlugins"].as_object_mut() else {
        return Ok(());
    };
    if plugins.remove(id).is_none() {
        return Ok(());
    }
    if plugins.is_empty()
        && let Some(object) = value.as_object_mut()
    {
        object.remove("enabledPlugins");
    }
    let text = serde_json::to_string_pretty(&value).map_err(|e| e.to_string())? + "\n";
    crate::atomic::write(&path, &text, None)
        .map_err(|e| format!("cannot save {}: {e}", short(&path)))
}

fn trust_codex_project(home: &Path, dir: &Path) -> Result<(), String> {
    if codex_trusted(home, dir) {
        return Ok(());
    }
    let path = dir.to_string_lossy();
    edit_toml(
        &codex_config(home),
        "projects",
        &path,
        "trust_level",
        Some(json!("trusted")),
    )
}

pub fn set_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let agent = value["agent"].as_str().ok_or("agent is missing")?;
    let what = value["what"].as_str().ok_or("what is missing")?;
    if !AGENTS.contains(&agent) {
        return Err(format!("the page cannot change plugins in {agent}"));
    }
    if what == "trust" {
        if agent != "codex" {
            return Err("only Codex has project trust on this page".into());
        }
        let dir =
            resolve(value["dir"].as_str().unwrap_or_default())?.ok_or("pick a project to trust")?;
        let home = home().ok_or("cannot find your home folder")?;
        trust_codex_project(&home, &dir)?;
        return Ok(json!({ "ok": true }).to_string());
    }
    let tool = value["tool"].as_str().ok_or("tool is missing")?;
    let on = value["on"].as_bool();
    let m = market()?;
    if !m.tools.iter().any(|t| t == tool) {
        return Err(format!("{tool} is not a tool plugin in the marketplace"));
    }
    let home = home().ok_or("cannot find your home folder")?;
    let repo = root()?;
    let id = format!("{tool}@{}", m.name);
    let state = |h: &Path| {
        if agent == "claude" {
            read_claude(h, &m, &repo)
        } else {
            read_codex(h, &m, &repo)
        }
    };
    let config = codex_config(&home);
    match what {
        "mac" => {
            let on = on.ok_or("on is missing")?;
            if on {
                ensure_market(agent, &home, &m, &repo)?;
                if agent == "claude" {
                    run(agent, &home, &["plugin", "install", &id, "--scope", "user"])?;
                    run(agent, &home, &["plugin", "disable", &id, "--scope", "user"])?;
                } else {
                    run(agent, &home, &["plugin", "add", &id])?;
                    edit_toml(&config, "plugins", &id, "enabled", Some(json!(false)))?;
                }
            } else if agent == "claude" {
                run(
                    agent,
                    &home,
                    &["plugin", "uninstall", &id, "--scope", "user"],
                )?;
            } else {
                run(agent, &home, &["plugin", "remove", &id])?;
            }
        }
        "every" => {
            let on = on.ok_or("on is missing")?;
            if !state(&home).added.contains(&id) {
                return Err(format!("add {tool} to this computer in {agent} first"));
            }
            if agent == "claude" {
                let verb = if on { "enable" } else { "disable" };
                run(agent, &home, &["plugin", verb, &id, "--scope", "user"])?;
            } else {
                edit_toml(&config, "plugins", &id, "enabled", Some(json!(on)))?;
            }
        }
        "project" => {
            let dir = resolve(value["dir"].as_str().unwrap_or_default())?
                .ok_or("pick a project for a project setting")?;
            let file = if agent == "claude" {
                dir.join(".claude/settings.local.json")
            } else {
                dir.join(".codex/config.toml")
            };
            crate::workspace::no_links_between(&dir, &file)?;
            if fs::symlink_metadata(&file).is_ok_and(|m| m.file_type().is_symlink()) {
                return Err(format!(
                    "{} is a link, so the page does not write through it",
                    short(&file)
                ));
            }
            if on == Some(true) && !state(&home).added.contains(&id) {
                return Err(format!("add {tool} to this computer in {agent} first"));
            }
            if agent == "claude" {
                match on {
                    Some(on) => {
                        let verb = if on { "enable" } else { "disable" };
                        run(agent, &dir, &["plugin", verb, &id, "--scope", "local"])?;
                    }
                    None => clear_claude_project(&dir, &id)?,
                }
            } else {
                if on.is_some() && !codex_trusted(&home, &dir) {
                    return Err(
                        "trust this project in Codex first, with the Trust button on this page"
                            .into(),
                    );
                }
                edit_toml(
                    &dir.join(".codex/config.toml"),
                    "plugins",
                    &id,
                    "enabled",
                    on.map(|b| json!(b)),
                )?;
            }
        }
        _ => return Err(format!("unknown setting {what}")),
    }
    Ok(json!({ "ok": true }).to_string())
}

fn dirs(path: &Path) -> Vec<(String, PathBuf)> {
    let mut list: Vec<(String, PathBuf)> = fs::read_dir(path)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
        .collect();
    list.sort();
    list
}

fn plugin_state(agent: &str, home: &Path, id: &str) -> &'static str {
    let on = if agent == "Claude" {
        let installed = read_json(&claude_home(home).join("plugins/installed_plugins.json"));
        if installed["plugins"][id].is_null() {
            return "not installed";
        }
        read_json(&claude_home(home).join("settings.json"))["enabledPlugins"][id] != false
    } else {
        let table = &read_toml(&codex_config(home))["plugins"][id];
        if table.is_null() {
            return "not installed";
        }
        table["enabled"] != false
    };
    if on { "on" } else { "off" }
}

fn skill_sources(home: &Path, name: &str) -> Vec<Value> {
    let (plugin, skill) = name
        .split_once(':')
        .map_or((None, name), |(p, s)| (Some(p), s));
    let mut found = Vec::new();
    for (agent, cache) in [
        ("Claude", claude_home(home).join("plugins/cache")),
        ("Codex", home.join(".codex/plugins/cache")),
    ] {
        for (market, market_dir) in dirs(&cache) {
            for (name, plugin_dir) in dirs(&market_dir) {
                if plugin.is_some_and(|p| p != name) {
                    continue;
                }
                let hit = dirs(&plugin_dir)
                    .into_iter()
                    .map(|(_, v)| v.join("skills").join(skill))
                    .find(|d| d.join("SKILL.md").is_file());
                if let Some(dir) = hit.or_else(|| plugin.map(|_| plugin_dir.clone())) {
                    let id = format!("{name}@{market}");
                    let state = plugin_state(agent, home, &id);
                    found.push(json!({ "agent": agent, "plugin": id, "state": state, "path": short(&dir) }));
                }
            }
        }
    }
    let catalog = home.join(".codex/.tmp/plugins/plugins");
    for (name, dir) in dirs(&catalog) {
        let skill_dir = dir.join("skills").join(skill);
        if plugin.is_none_or(|p| p == name) && skill_dir.join("SKILL.md").is_file() {
            found.push(json!({ "agent": "Codex", "plugin": name, "state": "not installed", "path": short(&skill_dir) }));
        }
    }
    if plugin.is_none() {
        for (agent, dir) in [
            ("Claude", claude_home(home).join("skills")),
            ("Codex", home.join(".codex/skills")),
            ("Shared", home.join(".agents/skills")),
        ] {
            let skill_dir = dir.join(skill);
            if skill_dir.join("SKILL.md").is_file() {
                found.push(json!({ "agent": agent, "plugin": null, "state": "user skill", "path": short(&skill_dir) }));
            }
        }
    }
    found
}

pub fn skill_sources_json(names: &str) -> Result<String, String> {
    let home = home().ok_or("cannot find the home folder")?;
    let skills: Vec<Value> = names
        .split(',')
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(|n| json!({ "name": n, "sources": skill_sources(&home, n) }))
        .collect();
    Ok(json!({ "skills": skills }).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_where_an_outside_skill_comes_from() {
        let home = std::env::temp_dir().join(format!("whystack-sources-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let skill = |dir: &str| {
            fs::create_dir_all(home.join(dir)).unwrap();
            fs::write(home.join(dir).join("SKILL.md"), "x").unwrap();
        };
        skill(".codex/plugins/cache/openai-curated/gmail/1.0.0/skills/gmail");
        skill(".codex/.tmp/plugins/plugins/superpowers/skills/writing-plans");
        fs::write(
            home.join(".codex/config.toml"),
            "[plugins.\"gmail@openai-curated\"]\nenabled = false\n",
        )
        .unwrap();

        let gmail = skill_sources(&home, "gmail:gmail");
        assert_eq!(gmail.len(), 1);
        assert_eq!(gmail[0]["plugin"], "gmail@openai-curated");
        assert_eq!(gmail[0]["state"], "off");
        fs::create_dir_all(home.join(".codex/plugins/cache/openai-curated-remote/gmail/0.1.0"))
            .unwrap();
        assert_eq!(
            skill_sources(&home, "gmail:gmail")[1]["state"],
            "not installed"
        );
        let plans = skill_sources(&home, "writing-plans");
        assert_eq!(plans[0]["plugin"], "superpowers");
        assert_eq!(plans[0]["state"], "not installed");
        assert!(skill_sources(&home, "gone").is_empty());
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn reads_the_type_from_plugin_json_then_the_folder() {
        let dir = std::env::temp_dir().join(format!("whystack-type-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("roles/x")).unwrap();
        fs::create_dir_all(dir.join("mods/y/.claude-plugin")).unwrap();
        fs::create_dir_all(dir.join("tools/z")).unwrap();
        let typed = |t: &str| {
            json!({ "extensions": { "com.whykothari.whystack": { "plugin-type": t } } }).to_string()
        };
        fs::write(dir.join("roles/x/plugin.json"), typed("tool")).unwrap();
        fs::write(dir.join("mods/y/.claude-plugin/plugin.json"), typed("mod")).unwrap();
        fs::write(dir.join("tools/z/plugin.json"), typed("other")).unwrap();
        assert_eq!(plugin_type(&dir, &json!({ "source": "./roles/x" })), "tool");
        assert_eq!(
            plugin_type(&dir, &json!({ "source": { "path": "./mods/y" } })),
            "mod"
        );
        assert_eq!(plugin_type(&dir, &json!({ "source": "./tools/z" })), "tool");
        assert_eq!(
            plugin_type(&dir, &json!({ "source": "./roles/none" })),
            "role"
        );
        assert_eq!(plugin_type(&dir, &json!({ "source": "./other/w" })), "");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn sets_a_line_and_keeps_the_rest() {
        let text = "model = \"x\" # mine\n\n[plugins.\"a@m\"]\nenabled = true\n\n[other]\nk = 1\n";
        let off = set_line(text, "plugins.\"a@m\"", "enabled", Some("false"));
        assert_eq!(
            off,
            "model = \"x\" # mine\n\n[plugins.\"a@m\"]\nenabled = false\n\n[other]\nk = 1\n"
        );
        let new = set_line(text, "plugins.\"b@m\"", "enabled", Some("true"));
        assert!(new.starts_with(text.trim_end()));
        assert!(new.ends_with("\n\n[plugins.\"b@m\"]\nenabled = true\n"));
        let gone = set_line(text, "plugins.\"a@m\"", "enabled", None);
        assert_eq!(gone, "model = \"x\" # mine\n\n[other]\nk = 1\n");
        assert_eq!(
            set_line("", "p.\"a\"", "enabled", Some("true")),
            "[p.\"a\"]\nenabled = true\n"
        );
        let long = set_line("[t]\nenabled_x = 1\n", "t", "enabled", Some("true"));
        assert_eq!(long, "[t]\nenabled = true\nenabled_x = 1\n");
    }

    #[test]
    fn finds_a_header_in_any_form() {
        let want = Some(vec!["mcp_servers".to_string(), "team".to_string()]);
        for line in [
            "[mcp_servers.team]",
            "[mcp_servers.team] # mine",
            "  [ mcp_servers . team ]  ",
            "[mcp_servers.\"team\"]",
            "['mcp_servers'.'team']#x",
        ] {
            assert_eq!(header_of(line), want, "{line}");
        }
        assert_eq!(header_of("[[mcp_servers.team]]"), None);
        assert_eq!(header_of("[mcp_servers.team] x = 1"), None);
        assert_eq!(
            header_of("[projects.\"/a/b.c\"]"),
            Some(vec!["projects".to_string(), "/a/b.c".to_string()])
        );
        let text = "[mcp_servers.team] # mine\nurl = \"https://a.example\"\n";
        let off = set_line(text, "mcp_servers.\"team\"", "enabled", Some("false"));
        assert_eq!(
            off,
            "[mcp_servers.team] # mine\nenabled = false\nurl = \"https://a.example\"\n"
        );
    }

    #[test]
    fn refuses_a_file_that_it_cannot_read() {
        let dir = std::env::temp_dir().join(format!("whystack-read-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let file = dir.join("config.toml");
        assert_eq!(read_config(&file).unwrap(), "");
        fs::write(&file, b"a = \"\xff\"\n").unwrap();
        assert!(edit_toml(&file, "t", "x", "enabled", Some(json!(true))).is_err());
        assert_eq!(fs::read(&file).unwrap(), b"a = \"\xff\"\n");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn refuses_a_key_that_needs_escapes() {
        assert!(quoted("a\"b").is_err());
        assert_eq!(quoted("figma@whystack").unwrap(), "\"figma@whystack\"");
    }

    #[test]
    fn edits_a_toml_file() {
        let dir = std::env::temp_dir().join(format!("whystack-plugins-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let file = dir.join("config.toml");
        fs::write(&file, "# top\n[plugins.\"a@m\"]\nenabled = true\n").unwrap();
        edit_toml(&file, "plugins", "a@m", "enabled", Some(json!(false))).unwrap();
        edit_toml(
            &file,
            "projects",
            "/x/y",
            "trust_level",
            Some(json!("trusted")),
        )
        .unwrap();
        let text = fs::read_to_string(&file).unwrap();
        assert_eq!(
            text,
            "# top\n[plugins.\"a@m\"]\nenabled = false\n\n[projects.\"/x/y\"]\ntrust_level = \"trusted\"\n"
        );
        edit_toml(&file, "plugins", "a@m", "enabled", None).unwrap();
        assert!(!fs::read_to_string(&file).unwrap().contains("a@m"));
        fs::write(
            &file,
            "[mcp_servers.figma]\nurl = \"https://f\"\nenabled_tools = [\"a\"]\n",
        )
        .unwrap();
        edit_toml(&file, "mcp_servers", "figma", "enabled", Some(json!(false))).unwrap();
        let text = fs::read_to_string(&file).unwrap();
        assert!(text.starts_with("[mcp_servers.figma]\nenabled = false\n"));
        assert!(text.contains("enabled_tools"));
        edit_toml(&file, "mcp_servers", "figma", "enabled", None).unwrap();
        assert!(!fs::read_to_string(&file).unwrap().contains("enabled ="));
        let _ = fs::remove_dir_all(&dir);
    }
}
