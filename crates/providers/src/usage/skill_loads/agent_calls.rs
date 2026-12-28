use super::*;

const READERS: [&str; 5] = ["read", "bash", "read_file", "view_file", "run_command"];

pub(super) fn from_log(text: &str, kind: Kind, fallback: u64, cwd: Option<&Path>) -> Counts {
    let mut out = Counts::default();
    let records = text.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok());
    if kind == Kind::Grok {
        grok(records, fallback, cwd, &mut out);
        return out;
    }
    for record in records {
        let time = if kind == Kind::Antigravity { &record["created_at"] } else { &record["timestamp"] };
        let day = time.as_str().and_then(date_day).unwrap_or(fallback);
        let mut counts = DayCounts::default();
        match kind {
            Kind::Antigravity => antigravity(&record, &mut counts),
            Kind::Copilot => copilot(&record, cwd, &mut counts),
            _ => pi(&record, cwd, &mut counts),
        }
        out.add_day(day, &counts);
    }
    out
}

fn add(loads: &mut Loads, name: &str) {
    *loads.entry(name.to_string()).or_default() += 1;
}

pub(crate) fn tool_reads(input: &Value, cwd: Option<&Path>) -> Vec<String> {
    let mut paths = Vec::new();
    json_paths(input, "", &mut paths);
    let home = home();
    let mut keys: Vec<String> = paths.iter().map(|p| skill_key(p, home.as_deref(), cwd)).collect();
    keys.sort();
    keys.dedup();
    keys
}

fn call(name: &str, input: &Value, cwd: Option<&Path>, counts: &mut DayCounts) {
    if let Some(server) = mcp_server(name) {
        add(&mut counts.mcp, server);
    }
    if READERS.contains(&name) {
        tool_reads(input, cwd).iter().for_each(|key| add(&mut counts.skills, key));
    }
}

fn copilot(record: &Value, cwd: Option<&Path>, counts: &mut DayCounts) {
    let data = &record["data"];
    if record["checkpoint"] == true {
        return;
    }
    match record["type"].as_str() {
        Some("skill.invoked") => {
            let name = data["name"].as_str().unwrap_or("");
            let dir = data["path"].as_str().and_then(|p| p.strip_suffix("/SKILL.md"));
            let key = match (data["pluginName"].as_str(), dir) {
                (Some(plugin), _) => format!("{plugin}:{name}"),
                (None, Some(dir)) => skill_key(dir, home().as_deref(), cwd),
                _ => name.to_string(),
            };
            add(&mut counts.skills, &key);
        }
        Some("tool.execution_start") => {
            let home = home();
            let reads = copilot_reads(record);
            reads.iter().for_each(|path| add(&mut counts.skills, &skill_key(path, home.as_deref(), cwd)));
            let server = data["mcpConfigServerName"].as_str().or(data["mcpServerName"].as_str());
            server.into_iter().for_each(|s| add(&mut counts.mcp, s));
        }
        _ => {}
    }
}

pub(super) fn decoded(value: &Value) -> Value {
    value.as_str().and_then(|text| serde_json::from_str(text).ok()).unwrap_or_else(|| value.clone())
}

fn antigravity(record: &Value, counts: &mut DayCounts) {
    for tool in record["tool_calls"].as_array().into_iter().flatten() {
        let args: Map<String, Value> =
            tool["args"].as_object().into_iter().flatten().map(|(k, v)| (k.clone(), decoded(v))).collect();
        if tool["name"] == "call_mcp_tool" {
            args.get("ServerName").and_then(Value::as_str).into_iter().for_each(|s| add(&mut counts.mcp, s));
        } else {
            call(tool["name"].as_str().unwrap_or(""), &Value::Object(args), None, counts);
        }
    }
}

fn pi(record: &Value, cwd: Option<&Path>, counts: &mut DayCounts) {
    let message = &record["message"];
    let blocks = || message["content"].as_array().into_iter().flatten();
    match message["role"].as_str().filter(|_| record["type"] == "message") {
        Some("assistant") => blocks()
            .filter(|b| b["type"] == "toolCall")
            .for_each(|b| call(b["name"].as_str().unwrap_or(""), &b["arguments"], cwd, counts)),
        Some("toolResult") => message["nestedCalls"]["calls"]
            .as_array()
            .into_iter()
            .flatten()
            .for_each(|c| call(c["name"].as_str().unwrap_or(""), &c["arguments"], cwd, counts)),
        Some("user") => message["content"]
            .as_str()
            .into_iter()
            .chain(blocks().filter_map(|b| b["text"].as_str()))
            .filter_map(pi_skill)
            .for_each(|dir| add(&mut counts.skills, &skill_key(dir, home().as_deref(), cwd))),
        _ => {}
    }
}

fn pi_skill(text: &str) -> Option<&str> {
    let head = text.strip_prefix("<skill name=\"")?.lines().next()?;
    head.split_once("location=\"")?.1.split_once('"')?.0.strip_suffix("/SKILL.md")
}

fn grok(records: impl Iterator<Item = Value>, fallback: u64, cwd: Option<&Path>, out: &mut Counts) {
    let mut kinds: HashMap<String, String> = HashMap::new();
    let mut seen: HashSet<(String, String)> = HashSet::new();
    for record in records {
        let update = &record["params"]["update"];
        let Some(id) = update["toolCallId"].as_str() else { continue };
        if let Some(kind) = update["kind"].as_str() {
            kinds.entry(id.to_string()).or_insert_with(|| kind.to_string());
        }
        let mut counts = DayCounts::default();
        let input = &update["rawInput"];
        if let Some((server, _)) = input["tool_name"].as_str().and_then(|t| t.split_once("__")) {
            add(&mut counts.mcp, server);
        }
        if let Some(skill) = input["skill"].as_str() {
            add(&mut counts.skills, skill);
            kinds.insert(id.to_string(), "skill".to_string());
        }
        if kinds.get(id).is_some_and(|k| k == "read" || k == "execute") {
            let places = json!({ "input": input, "locations": update["locations"], "path": input["target_file"] });
            tool_reads(&places, cwd).iter().for_each(|key| add(&mut counts.skills, key));
        }
        counts.skills.retain(|name, _| seen.insert((id.to_string(), name.clone())));
        counts.mcp.retain(|name, _| seen.insert((id.to_string(), name.clone())));
        let day = record["timestamp"].as_u64().map_or(fallback, |s| s / 86_400);
        out.add_day(day, &counts);
    }
}
