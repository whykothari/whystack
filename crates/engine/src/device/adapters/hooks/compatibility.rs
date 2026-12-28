use super::*;

pub(super) fn same(a: &Value, b: &Value) -> bool {
    a["command"].is_string()
        && a["command"] == b["command"]
        && a["event"] == b["event"]
        && a["matcher"].as_str().unwrap_or_default() == b["matcher"].as_str().unwrap_or_default()
}

fn enabled(config: &Value, name: &str, settings: &Value) -> bool {
    let listed = |key: &str| config["plugins"][key].as_array().is_some_and(|a| a.iter().any(|v| v == name));
    if listed("disabled") {
        return false;
    }
    if listed("enabled") {
        return true;
    }
    let mut active = false;
    for (key, value) in settings["enabledPlugins"].as_object().into_iter().flatten() {
        if key.split('@').next() == Some(name) {
            if value == false {
                return false;
            }
            active |= value == true;
        }
    }
    active
}

fn reads_cursor(config: &Value) -> bool {
    config["features"]["cursor_hook_entries"] == true && config["compat"]["cursor"]["hooks"] != false
}

fn live(item: &Value, agent: &str) -> bool {
    item["agents"][agent] == "runs"
}

fn overlaps(item: &Value, other: &Value, format: agents::Format) -> bool {
    if item["project"] != other["project"] {
        return false;
    }
    let root = item["_roots"]["stack"].as_str();
    let entries = item.get("_stackEntries").unwrap_or(&item["entries"]);
    entries.as_array().into_iter().flatten().any(|e| {
        if !e["event"].as_str().is_some_and(|event| format.event(event).is_some()) {
            return false;
        }
        let mut data = e.clone();
        if let (Some(root), Some(command)) = (root, e["command"].as_str()) {
            data["command"] = json!(command.replace("${CLAUDE_PLUGIN_ROOT}", root).replace("${PLUGIN_ROOT}", root));
        }
        other["entries"].as_array().into_iter().flatten().any(|x| same(&data, x))
    })
}

pub(super) fn sharing(agent: &str, connected: &[String]) -> Vec<String> {
    let mut notes = vec![];
    let same = |id: &&String| agents::canonical(id) == agents::canonical(agent);
    let names: Vec<_> = connected.iter().filter(same).map(|id| connected_agents::name_of(id)).collect();
    if names.len() > 1 {
        notes.push(format!("{} share one hook file. A change here changes both", names.join(" and ")));
    }
    if agent == "grok" {
        notes.push(format!("{} runs hooks only in a folder that you trust", connected_agents::name_of(agent)));
    }
    notes
}

pub(super) fn limits(item: &Value, agent: &str) -> Vec<(&'static str, String)> {
    let mut out = vec![];
    if agent == "antigravity" && checks::exits_two(item) {
        let text = "Antigravity ignores exit code 2, so this hook cannot block there unless it prints a decision";
        out.push(("exit", text.to_owned()));
    }
    if item["kind"] == "plugin" && agents::get(agent).is_some() {
        let name = connected_agents::name_of(agent);
        let matched = item["entries"].as_array().into_iter().flatten().any(|e| e["matcher"].is_string());
        let text = if matched && agent != "grok" {
            format!("{name} has other tool names and input than Claude Code. Check the matcher and the script")
        } else {
            format!("{name} sends other input than Claude Code. Check that the script can read it")
        };
        out.push(("input", text));
    }
    out
}

impl Page<'_> {
    fn inherited(&self, item: &Value, format: agents::Format) -> Option<&'static str> {
        let agent = format.id;
        let config = &self.grok;
        let project = item["project"].is_string();
        let claude = match agent {
            "cursor" => true,
            "grok" => config["compat"]["claude"]["hooks"] != false,
            "copilot" => project,
            _ => return None,
        };
        if !checks::supported(&item["entries"], agent).as_array().is_some_and(|v| !v.is_empty()) {
            return None;
        }
        if agent == "grok"
            && item["_roots"]["claude"].is_string()
            && enabled(config, item["name"].as_str()?, &self.settings)
        {
            return Some("runs through Claude");
        }
        let reaches = |source: &str| {
            self.items
                .values()
                .filter(|other| !other["plugin"].is_string() && other["id"] != item["_replaces"])
                .any(|other| live(other, source) && overlaps(item, other, format))
        };
        if claude && (reaches("claude") || agent == "grok" && overlaps(item, &self.local, format)) {
            return Some("runs through Claude");
        }
        if agent == "grok" && reads_cursor(config) && (live(item, "cursor") || reaches("cursor")) {
            return Some("runs through Cursor");
        }
        None
    }

    pub(super) fn compatibility(&mut self) {
        self.grok = self.errors.read(&self.home.join(".grok/config.toml"));
        let file = Claude.settings(self.home).with_file_name("settings.local.json");
        let doc = self.errors.read(&file);
        let local: Vec<_> = self.errors.entries(&file, &doc["hooks"]).into_iter().map(|e| e.data).collect();
        self.local = json!({"entries":local});
        let mut updates = vec![];
        for (key, item) in &self.items {
            for format in agents::ALL {
                if let Some(reason) = self.inherited(item, format) {
                    updates.push((key.clone(), format.id, reason));
                }
            }
        }
        for (key, agent, reason) in updates {
            let item = self.items.get_mut(&key).unwrap();
            if live(item, agent) {
                let name = connected_agents::name_of(agent);
                let text = format!("{name} can run this hook twice, because it also {reason}");
                checks::check(item, "twice", false, text);
            } else {
                item["agents"][agent] = json!(reason);
            }
        }
        for item in self.items.values_mut() {
            if !item["agents"]["copilot"].is_null() {
                item["agents"]["vscode"] = item["agents"]["copilot"].clone();
            }
        }
    }

    pub(super) fn targets<'a>(&self, item: &Value, selected: &[&'a str], on: bool) -> Result<Vec<&'a str>, String> {
        let mut targets = vec![];
        let plugin = item["plugin"].is_string();
        for &agent in selected {
            if let Some(reason) = item["agents"][agent].as_str().filter(|s| s.starts_with("runs through")) {
                return Err(format!("{} already has this hook. It {reason}.", connected_agents::name_of(agent)));
            }
            if on && let Some(format) = agents::get(agent) {
                if let Some(reason) = self.inherited(item, format) {
                    return Err(format!("{} already has this hook. It {reason}.", connected_agents::name_of(agent)));
                }
                let via_claude = selected.contains(&"claude")
                    && match agent {
                        "grok" if plugin => {
                            !self.grok["plugins"]["disabled"].as_array().is_some_and(|a| a.contains(&item["name"]))
                        }
                        "grok" => self.grok["compat"]["claude"]["hooks"] != false,
                        "cursor" => !plugin,
                        _ => false,
                    };
                let via_cursor = agent == "grok" && selected.contains(&"cursor") && reads_cursor(&self.grok);
                if via_claude || via_cursor {
                    continue;
                }
            }
            targets.push(agent);
        }
        Ok(targets)
    }
}
