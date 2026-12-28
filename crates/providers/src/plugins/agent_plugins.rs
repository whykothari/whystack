use super::*;

pub const LIMIT: Duration = Duration::from_secs(90);

pub struct Market {
    pub name: String,
    pub tools: Vec<String>,
    pub dirs: std::collections::HashMap<String, PathBuf>,
}

pub fn market() -> Result<Market, String> {
    market_in(&root()?)
}

pub fn market_in(stack: &Path) -> Result<Market, String> {
    let text = fs::read_to_string(stack.join(whystack_stack::plugins::CLAUDE_MARKETPLACE))
        .map_err(|e| format!("cannot read the marketplace: {e}"))?;
    let value: Value = serde_json::from_str(&text).map_err(|e| format!("the marketplace is not valid JSON: {e}"))?;
    let name = value["name"].as_str().ok_or("the marketplace has no name")?.to_string();
    let entries: Vec<&Value> = value["plugins"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| whystack_stack::plugins::plugin_type(stack, p) == "tool")
        .collect();
    let tools = entries.iter().filter_map(|p| p["name"].as_str().map(str::to_string)).collect();
    let dirs = entries
        .iter()
        .filter_map(|p| {
            Some((
                p["name"].as_str()?.to_string(),
                stack.join(p["source"].as_str().or_else(|| p["source"]["path"].as_str())?),
            ))
        })
        .collect();
    Ok(Market { name, tools, dirs })
}

pub fn read_json(path: &Path) -> Value {
    fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null)
}

pub fn read_toml(path: &Path) -> Value {
    fs::read_to_string(path).ok().and_then(|t| toml::from_str::<Value>(&t).ok()).unwrap_or(Value::Null)
}

pub fn same_dir(a: &str, b: &Path) -> bool {
    let a = Path::new(a);
    a == b || a.canonicalize().ok().as_deref() == b.canonicalize().ok().as_deref()
}

pub fn market_state(path: Option<&str>, repo: &Path) -> &'static str {
    match path {
        None => "missing",
        Some(p) if same_dir(p, repo) => "ok",
        Some(_) => "other",
    }
}

#[derive(Default)]
pub struct Agent {
    pub market: &'static str,
    pub added: HashSet<String>,
    pub every: Map<String, Value>,
    pub unreadable: Vec<String>,
}

pub fn can_be(unreadable: &str, tool: &str) -> bool {
    unreadable.is_empty() || tool_of(unreadable) == tool
}

impl Agent {
    pub fn may_have(&self, tool: &str, m: &Market) -> bool {
        !self.added.contains(&format!("{tool}@{}", m.name)) && self.unreadable.iter().any(|name| can_be(name, tool))
    }
}

pub fn claude_home(home: &Path) -> PathBuf {
    home.join(".claude")
}

pub fn read_claude(home: &Path, m: &Market, repo: &Path) -> Agent {
    let dir = claude_home(home);
    let known = read_json(&dir.join("plugins/known_marketplaces.json"));
    let entry = &known[&m.name];
    let path = entry["source"]["path"].as_str().or_else(|| entry["installLocation"].as_str());
    let installed = read_json(&dir.join("plugins/installed_plugins.json"));
    let added = installed["plugins"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, list)| list.as_array().into_iter().flatten().any(|i| i["scope"] == "user"))
        .map(|(id, _)| id.clone())
        .collect();
    let every = read_json(&dir.join("settings.json"))["enabledPlugins"].as_object().cloned().unwrap_or_default();
    Agent { market: market_state(path, repo), added, every, ..Agent::default() }
}

pub fn read_codex(home: &Path, m: &Market, repo: &Path) -> Agent {
    let config = read_toml(&codex_config(home));
    let path = config["marketplaces"][&m.name]["source"].as_str();
    let mut added = HashSet::new();
    let mut every = Map::new();
    for (id, table) in config["plugins"].as_object().into_iter().flatten() {
        let name = id.split('@').next().unwrap_or_default();
        if home.join(".codex/plugins/cache").join(&m.name).join(name).is_dir() {
            added.insert(id.clone());
        }
        every.insert(id.clone(), json!(table["enabled"] != false));
    }
    Agent { market: market_state(path, repo), added, every, ..Agent::default() }
}

pub fn added_tools(agent: &str) -> HashSet<String> {
    tools_where(agent, false)
}

pub fn enabled_tools(agent: &str) -> HashSet<String> {
    tools_where(agent, true)
}

pub fn tools_where(agent: &str, enabled: bool) -> HashSet<String> {
    let (Some(home), Ok(m), Ok(repo)) = (home(), market(), root()) else {
        return HashSet::new();
    };
    let state = read_agent(agent, &home, &m, &repo);
    let suffix = format!("@{}", m.name);
    m.tools
        .into_iter()
        .filter(|t| {
            let id = format!("{t}{suffix}");
            state.added.contains(&id) && (!enabled || state.every.get(&id) != Some(&json!(false)))
        })
        .collect()
}

pub fn project_value(agent: &str, home: &Path, dir: &Path, id: &str) -> Value {
    if matches!(agent, "copilot" | "vscode") {
        return copilot_value(dir, id);
    }
    if agent == "grok" {
        return grok_project(home, dir, tool_of(id));
    }
    if agent == "antigravity" {
        return agy_project(home, dir, tool_of(id));
    }
    if agent == "claude" {
        for file in ["settings.local.json", "settings.json"] {
            let value = &read_json(&dir.join(".claude").join(file))["enabledPlugins"][id];
            if value.is_boolean() {
                return value.clone();
            }
        }
        Value::Null
    } else if agent == "codex" {
        let value = &read_toml(&dir.join(".codex/config.toml"))["plugins"][id]["enabled"];
        if value.is_boolean() { value.clone() } else { Value::Null }
    } else {
        Value::Null
    }
}

pub fn codex_trusted(home: &Path, dir: &Path) -> bool {
    let config = read_toml(&codex_config(home));
    config["projects"][dir.to_string_lossy().as_ref()]["trust_level"] == "trusted"
}

pub fn resolve(dir: &str) -> Result<Option<PathBuf>, String> {
    if dir == "~" || dir.is_empty() { Ok(None) } else { whystack_projects::workspace::allowed(dir).map(Some) }
}

pub fn status_json(dir: &str) -> Result<String, String> {
    let project = resolve(dir)?;
    let home = home().ok_or("cannot find your home folder")?;
    let m = market()?;
    let repo = root()?;
    let mut agents = Map::new();
    let mut states = Vec::new();
    for agent in ALL_AGENTS {
        let found = crate::agents::connected_agents::usable(agent);
        if !found && !matches!(agent, "claude" | "codex") {
            continue;
        }
        let state = read_agent(agent, &home, &m, &repo);
        let mut info = json!({
            "found": found,
            "market": state.market,
            "unreadable": state.unreadable,
            "name": crate::agents::connected_agents::name_of(agent),
            "project": has_project(agent),
            "eachProject": each_project(agent),
            "projectNote": project_note(agent),
            "projectFile": project_file(agent),
            "command": start_command(agent),
            "homeNote": home_note(agent),
            "copies": matches!(agent, "codex" | "cursor" | "antigravity" | "grok"),
        });
        if let (Some(dir), "grok") = (&project, agent) {
            info["trusted"] = json!(grok_trusted(&home, dir));
        }
        if let (Some(dir), "codex") = (&project, agent) {
            info["trusted"] = json!(codex_trusted(&home, dir));
            info["tracked"] = json!(whystack_projects::files::tracked(dir, ".codex/config.toml"));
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
                    "unreadable": state.may_have(tool, &m),
                });
                if let Some(dir) = &project {
                    cell["project"] = project_value(agent, &home, dir, &id);
                    cell["canEnable"] = json!(match *agent {
                        "grok" => grok_can_enable(&home, dir, tool),
                        "antigravity" =>
                            state.every.get(&id) == Some(&json!(true))
                                || !state.added.contains(&id)
                                    && !state.may_have(tool, &m)
                                    && m.dirs.get(tool).is_some_and(|p| manifest_name(p, true).as_ref() == Some(tool)),
                        _ => state.added.contains(&id),
                    });
                }
                row[*agent] = cell;
            }
            row
        })
        .collect();
    let ours = format!("@{}", m.name);
    let mut outside: std::collections::BTreeMap<String, Value> = std::collections::BTreeMap::new();
    for (agent, state) in &states {
        let ids: Vec<&String> =
            if *agent == "claude" { state.added.iter().collect() } else { state.every.keys().collect() };
        for id in ids.into_iter().filter(|id| id.contains('@') && !id.ends_with(&ours)) {
            outside.entry(id.clone()).or_insert_with(|| json!({ "id": id }))[*agent] = json!(true);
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

pub fn run(agent: &str, dir: &Path, args: &[&str]) -> Result<(), String> {
    crate::agents::connected_agents::require(agent)?;
    let agent = if agent == "vscode" { "copilot" } else { agent };
    let bin = crate::agents::bin_of(agent).ok_or_else(|| format!("cannot find the {agent} CLI on this computer"))?;
    let mut command = Spec::new(bin);
    command.current_dir(dir).args(args);
    let (ok, text) = run_capped_all(&mut command, LIMIT)?;
    if ok {
        return Ok(());
    }
    let last =
        text.lines().rev().map(str::trim).find(|l| !l.is_empty() && !l.starts_with("WARNING")).unwrap_or("no output");
    let last: String = last.chars().take(300).collect();
    Err(format!("{agent} {} failed: {last}", args.join(" ")))
}

pub fn unreadable_error(agent: &str, tool: &str) -> String {
    format!("whystack cannot read if {agent} has {tool}. Check `plugin list` in {agent}")
}

pub fn ensure_market(agent: &str, home: &Path, m: &Market, repo: &Path, tool: &str) -> Result<(), String> {
    let state = read_agent(agent, home, m, repo);
    if state.may_have(tool, m) {
        return Err(unreadable_error(agent, tool));
    }
    match state.market {
        "ok" => Ok(()),
        "unknown" => Err(format!("cannot read the plugin list in {agent}")),
        "other" => Err(format!("{agent} has a marketplace named {} from another folder; remove it first", m.name)),
        _ => {
            let path = repo.to_string_lossy();
            run(agent, home, &["plugin", "marketplace", "add", &path])
        }
    }
}

pub fn read_config(path: &Path) -> Result<String, String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(format!("cannot read {}: {e}", short(path))),
    }
}

pub fn header_of(line: &str) -> Option<Vec<String>> {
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
                let k = if quoted { key.clone() } else { key.trim().to_string() };
                let bare = k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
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
