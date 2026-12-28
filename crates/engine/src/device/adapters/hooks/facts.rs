use super::*;
use whystack_providers::plugins::{read_json, read_toml};

const NAMES: [(&str, &str); 2] = [("claude", "Claude Code"), ("codex", "Codex")];

pub(super) fn is_set(item: &Value, agent: &str) -> bool {
    matches!(
        item["agents"][agent].as_str(),
        Some("runs" | "not trusted" | "off" | "runs through Claude" | "runs through Cursor")
    )
}

pub(super) fn known_market(home: &Path, agent: &str, market: &str) -> Option<String> {
    let text = |v: &Value| v.as_str().map(str::to_owned);
    if agent == "claude" {
        let doc = read_json(&Claude.settings(home).with_file_name("plugins").join("known_marketplaces.json"));
        let entry = &doc[market];
        let source = &entry["source"];
        ["repo", "url", "path"].iter().find_map(|k| text(&source[*k])).or_else(|| text(&entry["installLocation"]))
    } else {
        text(&read_toml(&Codex.settings(home))["marketplaces"][market]["source"])
    }
}

pub(super) fn market_to_add(
    home: &Path,
    stack: Option<&Path>,
    agent: &str,
    id: &str,
) -> Result<Option<String>, String> {
    let market = id.split_once('@').map_or(id, |(_, market)| market);
    if known_market(home, agent, market).is_some() {
        return Ok(None);
    }
    let own = stack.filter(|s| read_json(&s.join(whystack_stack::plugins::CLAUDE_MARKETPLACE))["name"] == market);
    own.map(|s| s.display().to_string())
        .or_else(|| NAMES.iter().find_map(|(other, _)| known_market(home, other, market)))
        .map(Some)
        .ok_or_else(|| format!("whystack does not know where the marketplace {market} is"))
}

fn first_sentence(text: &str) -> String {
    let line = text.trim().lines().next().unwrap_or_default();
    let ends = |(i, c): &(usize, char)| {
        matches!(c, '.' | '!' | '?') && line[i + 1..].chars().next().is_none_or(char::is_whitespace)
    };
    line[..line.char_indices().find(ends).map_or(line.len(), |(i, _)| i + 1)].to_owned()
}

fn program_owner(command: &str) -> Option<String> {
    let program = checks::program(command)?;
    let system = ["/bin", "/usr/bin", "/sbin", "/usr/sbin"].iter().any(|dir| Path::new(dir).join(&program).exists());
    let mut letters = program.chars();
    let first = letters.next().filter(|c| c.is_ascii_alphabetic() && !system)?;
    Some(first.to_ascii_uppercase().to_string() + letters.as_str())
}

impl Page<'_> {
    fn plugin_facts(&mut self, item: &mut Value) {
        let file = PathBuf::from(item["file"].as_str().unwrap_or_default());
        let roots: Vec<PathBuf> = item["_roots"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(_, v)| v.as_str().map(PathBuf::from))
            .collect();
        let Some(root) = roots.iter().find(|r| file.starts_with(r)) else {
            return;
        };
        let in_codex = file.starts_with(Codex.settings(self.home).with_file_name(""));
        let manifests = [".codex-plugin/plugin.json", ".claude-plugin/plugin.json", "plugin.json"];
        let manifest = manifests[usize::from(!in_codex)..]
            .iter()
            .map(|name| self.errors.read(&root.join(name)))
            .find(|doc| doc.is_object())
            .unwrap_or_default();
        let own = self.errors.read(&root.join("hooks/hooks.json"))["description"].clone();
        let about = own.as_str().or(manifest["description"].as_str());
        item["description"] = json!(about.map(first_sentence).filter(|text| !text.is_empty()));
        item["version"] = manifest["version"].clone();
        item["homepage"] = manifest["homepage"].clone();
        if item["source"] == "stack" {
            let repository = &manifest["repository"];
            item["repository"] = repository.get("url").unwrap_or(repository).clone();
        }
        let id = item["plugin"].as_str().unwrap_or_default().to_owned();
        let list = Claude.settings(self.home).with_file_name("plugins").join("installed_plugins.json");
        if !in_codex {
            item["installed"] = self.errors.read(&list)["plugins"][id][0]["installedAt"].clone();
        }
        let has = |names: &[&str]| roots.iter().any(|r| names.iter().any(|name| r.join(name).is_file()));
        item["_made"] = json!({
            "claude": has(&[".claude-plugin/plugin.json", "plugin.json"]),
            "codex": has(&manifests),
        });
    }

    pub(super) fn facts(&mut self) {
        let mut items = std::mem::take(&mut self.items);
        for item in items.values_mut() {
            let file = Path::new(item["file"].as_str().unwrap_or_default()).to_owned();
            let place = find_stack::short(&file);
            let own = self.stack.is_some_and(|s| file.starts_with(s));
            let agent = if item["_sources"][0].is_object() {
                item["_sources"][0]["agent"].as_str().unwrap_or_default().to_owned()
            } else if file.starts_with(Codex.settings(self.home).with_file_name("")) {
                "codex".to_owned()
            } else {
                "claude".to_owned()
            };
            let name = connected_agents::name_of(&agent);
            let from = if own {
                "whystack".to_owned()
            } else if let Some(dir) = item["project"].as_str() {
                file_name(Path::new(dir))
            } else if item["source"] == "plugin" {
                format!("{name} plugin")
            } else {
                let command = item["entries"][0]["command"].as_str().unwrap_or_default();
                program_owner(command).unwrap_or_else(|| name.to_owned())
            };
            let placed = matches!(item["source"].as_str(), Some("outside" | "project"));
            item["added"] = json!(if placed { format!("{from}, in {place}") } else { from.clone() });
            item["from"] = json!(from);
            if !item["_roots"].is_null() {
                self.plugin_facts(item);
            }
            item["related"] = self.related(item);
        }
        self.items = items;
    }

    pub(super) fn relations(&self, hooks: &mut [Value]) {
        let paths = |item: &Value| -> BTreeSet<PathBuf> {
            let list = item["scripts"].as_array().into_iter().flatten();
            list.filter_map(|s| Path::new(s["path"].as_str()?).canonicalize().ok()).collect()
        };
        let guards: Vec<_> = hooks.iter().map(paths).collect();
        let twin = |i: usize| {
            (hooks[i]["source"] == "outside")
                .then(|| {
                    (0..hooks.len()).find(|&n| hooks[n]["source"] == "stack" && !guards[i].is_disjoint(&guards[n]))
                })
                .flatten()
        };
        let mut found = Vec::new();
        for (i, h) in hooks.iter().enumerate() {
            let twin = twin(i).map(|n| &hooks[n]);
            let mut setup = json!({});
            let mut events = json!({});
            for agent in self.connected.iter().map(String::as_str) {
                events[agent] = checks::supported(&h["entries"], agent);
                if is_set(h, agent) || h["agents"][agent] == "not supported" {
                    continue;
                }
                let other = hooks.iter().enumerate().find(|(n, x)| {
                    let same = ["name", "source", "project"].iter().all(|key| x[*key] == h[*key]);
                    *n != i && is_set(x, agent) && (same || twin.is_some_and(|t| t["id"] == x["id"]))
                });
                setup[agent] = if let Some((_, other)) = other {
                    json!({"other":{"id":other["id"],"name":other["name"]}})
                } else {
                    self.can_set_up(h, agent, &events[agent])
                };
            }
            let twice: Vec<_> = self
                .connected
                .iter()
                .filter(|id| twin.is_some_and(|t| t["agents"][*id] == "runs") && h["agents"][*id] == "runs")
                .map(|id| connected_agents::name_of(id))
                .collect();
            let copy = twin.map(|t| json!({"id":t["id"],"name":t["name"]}));
            found.push(json!({"setup":setup,"events":events,"twice":twice,"copyOf":copy}));
        }
        for (h, more) in hooks.iter_mut().zip(found) {
            let h = h.as_object_mut().unwrap();
            h.remove("_made");
            h.extend(more.as_object().unwrap().clone());
        }
    }

    fn can_set_up(&self, h: &Value, agent: &str, events: &Value) -> Value {
        let runs = events.as_array().is_some_and(|list| !list.is_empty());
        if agents::get(agent).is_some() {
            return json!({"can":runs && (h["kind"]=="plugin" || h["source"]=="outside")});
        }
        if h["source"] == "outside" {
            return json!({"can":runs});
        }
        let made = h["kind"] == "plugin" || h["source"] == "plugin" && h["_made"][agent] == true;
        match h["plugin"].as_str().filter(|_| made && runs).map(|id| market_to_add(self.home, self.stack, agent, id)) {
            Some(Ok(market)) => json!({"can":true,"market":market}),
            _ => json!({"can":false}),
        }
    }
}
