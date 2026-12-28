use super::*;
use changes::Changes;
use live::Live;
use whystack_stack::stack_files::{parse, stack_lock, text_of};

type Plan = (Changes, serde_json::Map<String, Value>, Vec<Live>);

pub fn post(path: &str, body: &str) -> Result<String, String> {
    let request = parse(body)?;
    let home = find_stack::home().ok_or("cannot find home")?;
    let stack = find_stack::stack().ok();
    let _lock = if stack.is_some() { Some(stack_lock()?) } else { None };
    let (mut out, jobs) = {
        let _config = whystack_providers::plugins::config_lock();
        let projects = if path == "/api/hooks/save" { vec![] } else { project_dirs(&whystack_folders::state_dir()?)? };
        let mut page = Page::new(&home, stack.as_deref(), vec![], Errors::default());
        page.scan(&projects);
        let (changes, more, jobs) = page.plan(path, &request)?;
        let dry = request["dry"] == true;
        if !dry {
            jobs.iter().try_for_each(Live::ready)?;
        }
        let mut out = changes.apply(&home, stack.as_deref(), dry)?;
        out.as_object_mut().unwrap().extend(more);
        (out, if dry { vec![] } else { jobs })
    };
    let failed: Vec<_> = jobs.iter().filter_map(|job| job.run(&home, stack.as_deref()).err()).collect();
    if !failed.is_empty() {
        out["next"] = json!(format!("The change is saved, but an agent did not take it. {}", failed.join(". ")));
        out["failed"] = json!(true);
    }
    Ok(out.to_string())
}

pub(super) fn locations(dir: &Path) -> [(&'static str, PathBuf); 3] {
    [
        ("claude", Claude.settings(dir)),
        ("claude", Claude.settings(dir).with_file_name("settings.local.json")),
        ("codex", Codex.settings(dir).with_file_name("hooks.json")),
    ]
}

fn plugin_jobs(id: &str, agents: &[&str], on: bool) -> Vec<Live> {
    agents
        .iter()
        .filter(|agent| agents::get(agent).is_none())
        .map(|agent| Live::Plugin { agent: (*agent).to_owned(), id: id.to_owned(), on })
        .collect()
}

fn stack_id(stack: &Path, name: &str) -> Result<String, String> {
    let market = whystack_stack::stack_files::read_json(&stack.join(whystack_stack::plugins::CLAUDE_MARKETPLACE))?;
    Ok(format!("{name}@{}", text_of(&market, "name")?))
}

impl Page<'_> {
    pub(super) fn disabled(&mut self, dir: &Path, project: Option<&Path>) {
        let source = if project.is_some() { "project" } else { "outside" };
        let file = edit::off_file(self.home, project);
        let doc = self.errors.read(&file);
        for saved in doc["hooks"]["off"].as_array().into_iter().flatten() {
            let Some(path) = saved["file"].as_str().map(PathBuf::from) else { continue };
            let agent = locations(dir)
                .into_iter()
                .find(|(_, p)| p == &path)
                .map(|(a, _)| a)
                .or_else(|| agents::ALL.into_iter().find(|f| f.owns(dir, project.is_some(), &path)).map(|f| f.id));
            let Some(agent) = agent else {
                continue;
            };
            let Some(event) = saved["event"].as_str() else { continue };
            let encoded =
                saved["encoded"].as_str().and_then(|s| serde_json::from_str::<Value>(s).ok()).unwrap_or_default();
            let group = json!({"matcher":saved["matcher"],"hooks":[encoded.get("raw").unwrap_or(&saved["raw"])]});
            for entry in self.errors.entries(&file, &json!({event:[group]})) {
                let key = entry.key(source, project);
                let item =
                    self.items.entry(key.clone()).or_insert_with(|| entry_item(&key, &entry, source, &path, project));
                checks::record(item, agent, &entry, "off");
                checks::script(item, &entry, self.home, self.stack, project, None);
                item["_sources"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({"agent":agent,"file":path,"saved":saved,"data":entry.data,"group":saved["group"],"index":saved["index"],"shared":saved["shared"],"native":encoded["native"]}));
            }
        }
    }

    pub(super) fn plan(&self, path: &str, body: &Value) -> Result<Plan, String> {
        if body.get("dry").is_some_and(|v| !v.is_boolean() || (v == true && path != "/api/hooks/save")) {
            return Err("dry must be a boolean and is only available for save".into());
        }
        let mut c = Changes::default();
        let mut jobs = vec![];
        let mut more = json!({});
        let stack = || self.stack.ok_or("cannot find stack");
        if path == "/api/hooks/save" {
            let name = save::save(&mut c, stack()?, body)?;
            let id = stack_id(stack()?, &name)?;
            jobs = if body["new"] == true {
                let selected = save::selected(body)?;
                self.copy_new(&mut c, &name, &id, &selected, &Value::Null)?;
                plugin_jobs(&id, &selected, true)
            } else {
                self.copy_again(&mut c, &id)?;
                vec![Live::Refresh { id }]
            };
            more = json!({"name":name,"next":format!("Saved {name}.")});
        } else {
            let id = text_of(body, "id")?;
            let item = self.items.values().find(|v| v["id"] == id).ok_or("hook not found, reload hooks")?;
            let name = text_of(item, "name")?;
            let kind = if item["kind"] == "block" { "block" } else { text_of(item, "source")? };
            match (path, kind) {
                ("/api/hooks/off", _) => {
                    let agents = save::selected(body)?;
                    if agents.is_empty() {
                        return Err("select at least one agent".into());
                    }
                    let on = body["on"].as_bool().ok_or("on must be a boolean")?;
                    let agents = self.targets(item, &agents, on)?;
                    match kind {
                        "outside" | "project" => edit::switch(&mut c, self.home, item, &agents, on, &mut jobs)?,
                        "block" => return Err("Move this hook to whystack first".into()),
                        _ => {
                            let id = text_of(item, "plugin")?;
                            if kind == "stack" {
                                self.install(&mut c, item, &agents, on)?;
                                save::switch(&mut c, stack()?, id, &agents, on)?;
                            } else if agents.iter().any(|a| agents::get(a).is_some()) {
                                return Err("Only stack hooks can be copied to this agent".into());
                            }
                            jobs = plugin_jobs(id, &agents, on);
                        }
                    }
                    more["next"] = json!(format!("Turned {} {name}.", if on { "on" } else { "off" }));
                }
                ("/api/hooks/move", "outside" | "block") => {
                    let agents = edit::enabled(item);
                    let new = promote(&mut c, stack()?, self.home, item, &agents)?;
                    let id = stack_id(stack()?, &new)?;
                    self.copy_new(&mut c, &new, &id, &agents, &item["id"])?;
                    jobs = plugin_jobs(&id, &agents, true);
                    more = json!({"name":new,"next":format!("Moved {name} into whystack.")});
                }
                ("/api/hooks/remove", "outside") => {
                    edit::delete(&mut c, self.home, item)?;
                    more = json!({"gone":true,"next":format!("Removed {name}. The backup is in ~/.whystack/trash.")});
                }
                ("/api/hooks/edit", "outside" | "project") => {
                    let id = edit::text(&mut c, item, text_of(body, "text")?)?;
                    more = json!({"id":id,"next":format!("Saved {name}.")});
                }
                ("/api/hooks/script", "outside" | "project" | "block") => {
                    edit::script(&mut c, item, text_of(body, "path")?, text_of(body, "text")?)?;
                    more["next"] = json!(format!("Saved {name}."));
                }
                ("/api/hooks/refresh", "stack") => {
                    let id = text_of(item, "plugin")?;
                    self.copy_again(&mut c, id)?;
                    jobs.push(Live::Refresh { id: id.to_owned() });
                    more["next"] = json!(format!("Saved {name}."));
                }
                ("/api/hooks/move", _) => return Err("only outside hooks and stack blocks can move".into()),
                _ => return Err("this change is not available for this hook".into()),
            }
        }
        Ok((c, std::mem::take(more.as_object_mut().unwrap()), jobs))
    }
}

fn promote(c: &mut Changes, stack: &Path, home: &Path, item: &Value, agents: &[&str]) -> Result<String, String> {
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
    let data = &item["entries"][0];
    edit::delete(c, home, item)?;
    let mut group = json!({"hooks":[data["raw"]]});
    if !data["matcher"].is_null() {
        group["matcher"] = data["matcher"].clone();
    }
    let event = text_of(data, "event")?;
    let text = whystack_base::json_paths::pretty(&json!({"hooks":{event:[group]}}));
    save::save(c, stack, &json!({"name":name,"agents":agents,"new":true,"json":text}))
}
