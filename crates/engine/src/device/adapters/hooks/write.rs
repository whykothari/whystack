use super::*;
use changes::Changes;
use save::AGENTS;
use whystack_stack::stack_files::{parse, stack_lock, text_of};

pub fn post(path: &str, body: &str) -> Result<String, String> {
    let request = parse(body)?;
    let home = find_stack::home().ok_or("cannot find home")?;
    let stack = find_stack::stack().ok();
    let _lock = if stack.is_some() && path != "/api/hooks/trust" { Some(stack_lock()?) } else { None };
    let _config = whystack_providers::plugins::config_lock();
    let projects = if path == "/api/hooks/save" { vec![] } else { project_dirs(&whystack_folders::state_dir()?)? };
    let mut page = Page {
        home: &home,
        stack: stack.as_deref(),
        connected: vec![],
        settings: Value::Null,
        config: Value::Null,
        items: BTreeMap::new(),
        errors: Errors::default(),
    };
    if path != "/api/hooks/save" {
        page.scan(&projects);
    }
    page.execute(path, &request).map(|v| v.to_string())
}

pub(super) fn locations(dir: &Path) -> [(&'static str, PathBuf); 3] {
    [
        ("claude", Claude.settings(dir)),
        ("claude", Claude.settings(dir).with_file_name("settings.local.json")),
        ("codex", Codex.settings(dir).with_file_name("hooks.json")),
    ]
}

impl Page<'_> {
    pub(super) fn disabled(&mut self, dir: &Path) {
        let file = dir.join(".whystack/config.toml");
        let doc = self.errors.read(&file);
        for saved in doc["hooks"]["off"].as_array().into_iter().flatten() {
            let Some((agent, path)) = locations(dir).into_iter().find(|(_, p)| saved["file"] == json!(p)) else {
                continue;
            };
            let Some(event) = saved["event"].as_str() else { continue };
            let group = json!({"matcher":saved["matcher"],"hooks":[saved["raw"]]});
            for entry in self.errors.entries(&file, &json!({event:[group]})) {
                let key = entry.key("project", Some(dir));
                let item = self.items.entry(key.clone()).or_insert_with(|| {
                    let mut item = new_item(&key, &checks::name(entry.command()), "project", &path);
                    item["project"] = json!(dir);
                    item["entries"] = json!([entry.data]);
                    item
                });
                checks::record(item, agent, &entry, "off");
                item["_sources"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({"agent":agent,"file":path,"saved":saved,"data":entry.data}));
            }
        }
    }

    pub(super) fn execute(&self, path: &str, body: &Value) -> Result<Value, String> {
        if body.get("dry").is_some_and(|v| !v.is_boolean() || (v == true && path != "/api/hooks/save")) {
            return Err("dry must be a boolean and is only available for save".into());
        }
        let mut c = Changes::default();
        let stack = || self.stack.ok_or("cannot find stack");
        let mut name = None;
        if path == "/api/hooks/save" {
            name = Some(save::save(&mut c, stack()?, body)?);
        } else {
            let id = text_of(body, "id")?;
            let item = self.items.values().find(|v| v["id"] == id).ok_or("hook not found, reload hooks")?;
            match path {
                "/api/hooks/trust" => {
                    if body["agent"] != "codex" {
                        return Err("only Codex uses hook trust".into());
                    }
                    trust::grant(c.text(&Codex.settings(self.home))?, item)?;
                }
                "/api/hooks/move" | "/api/hooks/off" => {
                    let moving = path.ends_with("/move");
                    let (agents, on) = if moving {
                        (vec![], false)
                    } else {
                        let list = if body["agents"] == "all" { AGENTS.to_vec() } else { save::selected(body)? };
                        if list.is_empty() {
                            return Err("select at least one agent".into());
                        }
                        (list, body["on"].as_bool().ok_or("on must be a boolean")?)
                    };
                    if item["source"] == "outside" || item["kind"] == "block" {
                        name = Some(promote(&mut c, stack()?, item, &agents, on)?);
                    } else if item["source"] == "plugin" {
                        return Err("Turn off the plugin on the Plugins page".into());
                    } else if moving {
                        return Err("only outside hooks and stack blocks can move".into());
                    } else if item["source"] == "project" {
                        project(&mut c, item, &agents, on)?;
                    } else {
                        save::switch(&mut c, stack()?, text_of(item, "plugin")?, &agents, on)?;
                    }
                }
                _ => return Err("unknown hook route".into()),
            }
        }
        let mut out = c.apply(self.home, self.stack, body["dry"] == true)?;
        if let Some(name) = name {
            out["name"] = json!(name);
        }
        Ok(out)
    }
}

fn sources(item: &Value) -> impl DoubleEndedIterator<Item = &Value> {
    item["_sources"].as_array().into_iter().flatten()
}

fn remove(c: &mut Changes, s: &Value) -> Result<(), String> {
    let path = Path::new(text_of(s, "file")?);
    let event = text_of(&s["data"], "event")?;
    c.edit(path, |doc| {
        let doc = if s["source"] == "stack" { &mut doc[text_of(s, "agent")?] } else { doc };
        let hooks = if doc.get("hooks").is_some() { &mut doc["hooks"] } else { doc };
        let groups = hooks.get_mut(event).and_then(Value::as_array_mut).ok_or("event changed")?;
        let g = s["group"].as_u64().ok_or("missing group")? as usize;
        let i = s["index"].as_u64().ok_or("missing handler")? as usize;
        let group = groups.get_mut(g).ok_or("group changed")?;
        if group["matcher"] != s["data"]["matcher"] {
            return Err("matcher changed".into());
        }
        let entries = group["hooks"].as_array_mut().ok_or("handlers changed")?;
        if entries.get(i) != Some(&s["data"]["raw"]) {
            return Err("hook changed, reload hooks".into());
        }
        entries.remove(i);
        if entries.is_empty() {
            groups.remove(g);
        }
        if groups.is_empty() {
            hooks.as_object_mut().unwrap().remove(event);
        }
        Ok(())
    })
}

fn project(c: &mut Changes, item: &Value, agents: &[&str], on: bool) -> Result<(), String> {
    let dir = Path::new(text_of(item, "project")?);
    let config = dir.join(".whystack/config.toml");
    for s in sources(item).rev() {
        if !agents.contains(&text_of(s, "agent")?) || s.get("saved").is_some() != on {
            continue;
        }
        let data = &s["data"];
        let event = text_of(data, "event")?;
        let file = Path::new(text_of(s, "file")?);
        if on {
            c.edit(file, |doc| {
                let hooks = if doc.get("hooks").is_some()
                    || file == Claude.settings(dir)
                    || file.ends_with("settings.local.json")
                {
                    &mut doc["hooks"]
                } else {
                    doc
                };
                if hooks.is_null() {
                    *hooks = json!({})
                }
                let groups = hooks
                    .as_object_mut()
                    .ok_or("invalid hooks")?
                    .entry(event)
                    .or_insert(json!([]))
                    .as_array_mut()
                    .ok_or("invalid event")?;
                let mut group = json!({"hooks":[data["raw"]]});
                if !data["matcher"].is_null() {
                    group["matcher"] = data["matcher"].clone();
                }
                let saved = &s["saved"];
                let at = saved["group"].as_u64().map_or(groups.len(), |n| n as usize).min(groups.len());
                if saved["shared"] == true
                    && let Some(prior) = groups.get_mut(at)
                    && prior["matcher"] == data["matcher"]
                    && let Some(list) = prior.get_mut("hooks").and_then(Value::as_array_mut)
                {
                    let i = saved["index"].as_u64().map_or(list.len(), |n| n as usize);
                    list.insert(i.min(list.len()), data["raw"].clone());
                } else {
                    groups.insert(at, group);
                }
                Ok(())
            })?;
        } else {
            remove(c, s)?;
        }
        c.edit(&config, |doc| {
            if doc["hooks"].is_null() {
                doc["hooks"] = json!({});
            }
            let list = doc["hooks"]
                .as_object_mut()
                .ok_or("invalid project hooks")?
                .entry("off")
                .or_insert(json!([]))
                .as_array_mut()
                .ok_or("invalid hooks.off")?;
            if on {
                let index = list.iter().position(|v| v == &s["saved"]).ok_or("saved hook changed")?;
                list.remove(index);
            } else {
                let mut saved = json!({"file":file,"event":event,"raw":data["raw"],"group":s["group"],"index":s["index"],"shared":s["shared"]});
                if !data["matcher"].is_null() {
                    saved["matcher"] = data["matcher"].clone();
                }
                list.push(saved);
            }
            Ok(())
        })?;
    }
    Ok(())
}

fn promote(c: &mut Changes, stack: &Path, item: &Value, agents: &[&str], on: bool) -> Result<String, String> {
    let base = text_of(item, "name")?.to_ascii_lowercase().replace(|ch: char| !ch.is_ascii_alphanumeric(), "-");
    let base = base.trim_matches('-');
    let base = if base.is_empty() { "hook" } else { &base[..base.len().min(58)] };
    for file in [whystack_stack::plugins::CLAUDE_MARKETPLACE, whystack_stack::plugins::CODEX_MARKETPLACE] {
        whystack_stack::stack_files::read_json(&stack.join(file))?["plugins"]
            .as_array()
            .ok_or("missing plugins list")?;
    }
    let mut name = base.to_owned();
    for n in 2..=10000 {
        if save::free(stack, &name).is_ok() {
            break;
        }
        name = format!("{base}-{n}");
    }
    let mut enabled = vec![];
    let data = &item["entries"][0];
    for agent in AGENTS {
        let had = sources(item).any(|s| s["agent"] == agent);
        let enable = if agents.contains(&agent) { on } else { had };
        if enable {
            enabled.push(agent);
        }
    }
    for s in sources(item).rev() {
        remove(c, s)?;
    }
    let mut group = json!({"hooks":[data["raw"]]});
    if !data["matcher"].is_null() {
        group["matcher"] = data["matcher"].clone();
    }
    let event = text_of(data, "event")?;
    let text = whystack_base::json_paths::pretty(&json!({"hooks":{event:[group]}}));
    save::save(c, stack, &json!({"name":name,"agents":enabled,"new":true,"json":text}))
}
