use super::*;
use changes::Changes;
use whystack_stack::stack_files::text_of;

fn fingerprint(place: &Value) -> String {
    let mut raw = json!([place["native"], place["data"]["matcher"]]);
    raw.sort_all_objects();
    sha256(raw.to_string().as_bytes())
}

fn remember(c: &mut Changes, stack: &Path, agent: &str, id: &str, keys: Vec<String>) -> Result<(), String> {
    use whystack_base::toml_text::{parse, quote};
    use whystack_providers::plugins::set_line;
    let text = c.text(&stack.join("agents/stack.toml"))?;
    let mut expected = parse(text)?;
    if !expected[agent].is_null() && !expected[agent].is_object()
        || !expected[agent]["stackHooks"].is_null() && !expected[agent]["stackHooks"].is_object()
    {
        return Err(format!("invalid {agent} hook table"));
    }
    expected[agent]["stackHooks"][id] = json!(keys);
    let edited = set_line(text, &format!("{agent}.stackHooks"), &quote(id), Some(&json!(keys).to_string()));
    if parse(&edited)? != expected {
        return Err("cannot safely edit stack hooks".into());
    }
    *text = edited;
    Ok(())
}

fn entries_in(path: &Path, text: &str) -> Result<Value, String> {
    let doc = config_text::read(path, text)?;
    Ok(Errors::default().entries(path, &doc["hooks"]).into_iter().map(|e| e.data).collect())
}

fn available(item: &Value, agent: &str) -> Value {
    let entries = item.get("_stackEntries").unwrap_or(&item["entries"]);
    checks::supported(entries, agent)
}

pub(super) fn document(item: &Value, format: agents::Format) -> Result<Value, String> {
    let name = text_of(item, "name")?;
    let root = text_of(&item["_roots"], "stack")?;
    let entries = available(item, format.id);
    let mut doc = json!({});
    let place = json!({"native":{"name":format!("whystack-{name}")}});
    for entry in entries.as_array().into_iter().flatten() {
        let mut data = entry.clone();
        let command = text_of(entry, "command")?.replace("${CLAUDE_PLUGIN_ROOT}", root).replace("${PLUGIN_ROOT}", root);
        data["raw"]["command"] = json!(command);
        let mut native = Value::Null;
        if format.id == "antigravity" {
            native = place.clone();
            data["raw"]["type"] = json!("command");
        }
        format.insert(&mut doc, &data, &native)?;
    }
    if doc == json!({}) {
        let event = item["entries"][0]["event"].as_str().unwrap_or("this hook");
        return Err(format!("{} does not support {event}", connected_agents::name_of(format.id)));
    }
    Ok(doc)
}

impl Page<'_> {
    pub(super) fn match_installed(&mut self) {
        let Some(stack) = self.stack else { return };
        let prefs = self.errors.read(&stack.join("agents/stack.toml"));
        let mut owners = BTreeMap::new();
        for (key, item) in &mut self.items {
            if item["kind"] != "plugin" {
                continue;
            }
            let id = item["plugin"].as_str().unwrap().to_owned();
            for format in agents::ALL {
                let agent = format.id;
                let Some(keys) = prefs[agent]["stackHooks"][&id].as_array() else { continue };
                item["agents"][agent] = json!("off");
                for hash in keys.iter().filter_map(Value::as_str) {
                    owners.insert((agent, hash.to_owned()), key.clone());
                }
            }
        }
        let mut matches = vec![];
        self.items.retain(|_, item| {
            if item["source"] != "outside" {
                return true;
            }
            let sources = item["_sources"].as_array_mut().unwrap();
            let mut claimed = vec![];
            sources.retain(|s| {
                let Some(format) = s["agent"].as_str().and_then(agents::get) else { return true };
                if s["file"] != json!(self.home.join(format.home)) || s.get("saved").is_some() {
                    return true;
                }
                let Some(key) = owners.remove(&(format.id, fingerprint(s))) else { return true };
                matches.push((key, s.clone()));
                claimed.push(format.id);
                false
            });
            if sources.is_empty() {
                return false;
            }
            let first = sources[0]["file"].clone();
            claimed.retain(|a| !sources.iter().any(|s| s["agent"] == **a));
            for agent in claimed {
                item["agents"].as_object_mut().unwrap().shift_remove(agent);
            }
            item["file"] = first;
            item["where"] = json!(find_stack::short(Path::new(item["file"].as_str().unwrap())));
            true
        });
        for (key, s) in matches {
            let item = self.items.get_mut(&key).unwrap();
            let agent = s["agent"].as_str().unwrap();
            item["agents"][agent] = json!("runs");
            item.as_object_mut().unwrap().entry("_managed").or_insert(json!([])).as_array_mut().unwrap().push(s);
        }
    }

    pub(super) fn install(&self, c: &mut Changes, item: &Value, agents: &[&str], on: bool) -> Result<(), String> {
        let stack = self.stack.ok_or("cannot find stack")?;
        let id = text_of(item, "plugin")?;
        for format in agents.iter().filter_map(|a| agents::get(a)) {
            let agent = format.id;
            let file = self.home.join(format.home);
            let mut old: Vec<_> =
                item["_managed"].as_array().into_iter().flatten().filter(|s| s["agent"] == agent).collect();
            old.sort_by_key(|s| (s["group"].as_u64(), s["index"].as_u64()));
            for source in old.into_iter().rev() {
                edit::remove(c, source)?;
            }
            let mut keys = vec![];
            if on {
                let doc = document(item, format)?;
                let mut errors = Errors::default();
                let entries = format.entries(&doc, &file, &mut errors);
                c.edit(&file, |target| {
                    let prior = format.entries(target, &file, &mut errors);
                    for (entry, place) in entries {
                        if prior.iter().any(|(e, _)| compatibility::same(&e.data, &entry.data)) {
                            return Err(format!("{} already has this hook", connected_agents::name_of(agent)));
                        }
                        keys.push(fingerprint(&place));
                        let mut at = json!({"native":place["native"],"saved":true});
                        at["native"]["raw"] = place["native"]["raw"].clone();
                        format.insert(target, &entry.data, &at)?;
                    }
                    Ok(())
                })?;
            }
            remember(c, stack, agent, id, keys)?;
        }
        Ok(())
    }

    fn copy(&self, c: &mut Changes, mut item: Value, agents: &[&str]) -> Result<(), String> {
        let path = Path::new(text_of(&item["_roots"], "stack")?).join("hooks/hooks.json");
        let text = c.text(&path)?;
        if !text.is_empty() {
            item["_stackEntries"] = entries_in(&path, text)?;
        }
        self.install(c, &item, agents, true)
    }

    pub(super) fn copy_again(&self, c: &mut Changes, id: &str) -> Result<(), String> {
        let Some(item) = self.items.get(&format!("plugin:{id}")) else { return Ok(()) };
        let agents: Vec<_> = agents::ALL.iter().map(|a| a.id).filter(|a| item["agents"][*a] == "runs").collect();
        if agents.is_empty() { Ok(()) } else { self.copy(c, item.clone(), &agents) }
    }

    pub(super) fn copy_new(
        &self,
        c: &mut Changes,
        name: &str,
        id: &str,
        selected: &[&str],
        moved: &Value,
    ) -> Result<(), String> {
        let root = self.stack.ok_or("cannot find stack")?.join("hooks").join(name);
        let path = root.join("hooks/hooks.json");
        let entries = entries_in(&path, c.text(&path)?)?;
        let item = json!({"name":name,"plugin":id,"kind":"plugin","_roots":{"stack":root},"entries":entries,"_replaces":moved});
        let agents = self.targets(&item, selected, true)?;
        self.install(c, &item, &agents, true)
    }
}
