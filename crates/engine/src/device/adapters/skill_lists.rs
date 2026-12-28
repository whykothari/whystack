use super::*;
use whystack_stack::{agent_settings::offs, stack_files::toml_json};

struct List {
    agents: &'static [&'static str],
    file: &'static str,
    keys: &'static [&'static str],
}

const LISTS: &[List] = &[
    List { agents: &["copilot", "vscode"], file: ".copilot/settings.json", keys: &["disabledSkills"] },
    List { agents: &["antigravity"], file: ".gemini/config/skills.json", keys: &["exclude"] },
    List { agents: &["grok"], file: ".grok/config.toml", keys: &["skills", "disabled"] },
    List { agents: &["opencode"], file: ".config/opencode/opencode.json", keys: &["permissions"] },
    List { agents: &["pi"], file: ".pi/agent/settings.json", keys: &["skills"] },
];

impl List {
    fn id(&self) -> &'static str {
        self.agents[0]
    }

    fn settings(&self, home: &Path) -> PathBuf {
        let file = home.join(self.file);
        if self.id() == "opencode" && file.with_extension("jsonc").is_file() {
            return file.with_extension("jsonc");
        }
        file
    }

    fn entries(&self, stack: &Value, connected: &[&str]) -> Vec<Value> {
        let mut want = Vec::new();
        for name in connected.iter().flat_map(|id| offs(stack, id)) {
            let Some(name) = name.as_str() else { continue };
            let item = match self.id() {
                "pi" => json!(format!("-~/.agents/skills/{name}")),
                "opencode" => json!({"action":"skill", "resource":name, "effect":"deny"}),
                _ => json!(name),
            };
            if !want.contains(&item) {
                want.push(item);
            }
        }
        want
    }

    fn present(&self, list: &[Value], item: &Value) -> bool {
        if self.id() != "opencode" {
            return list.contains(item);
        }
        list.iter()
            .rev()
            .find(|v| {
                (v["action"] == "skill" || v["action"] == "*")
                    && (v["resource"] == item["resource"] || v["resource"].as_str().is_none_or(|s| s.contains('*')))
            })
            .is_some_and(|v| v == item)
    }
}

fn array(doc: &Value, keys: &[String]) -> Option<(usize, Vec<Value>)> {
    let mut node = doc;
    for (i, key) in keys.iter().enumerate() {
        let Some(next) = node.as_object()?.get(key) else { return Some((i + 1, Vec::new())) };
        node = next;
    }
    Some((keys.len() + 1, node.as_array()?.clone()))
}

fn assign(doc: &mut Value, keys: &[String], values: Vec<Value>, depth: usize) {
    if !values.is_empty() || depth > keys.len() {
        json_paths::set(doc, keys, Value::Array(values));
        return;
    }
    json_paths::del(doc, keys);
    for i in (depth.max(1)..keys.len()).rev() {
        if json_paths::get(doc, &keys[..i]) == Some(&json!({})) {
            json_paths::del(doc, &keys[..i]);
        }
    }
}

fn remove(values: &mut Vec<Value>, entries: &Value) -> Vec<Value> {
    let mut removed = Vec::new();
    for item in entries.as_array().into_iter().flatten() {
        if let Some(at) = values.iter().rposition(|v| v == item) {
            removed.push(json!([at, values.remove(at)]));
        }
    }
    removed
}

fn update(ctx: &mut Ctx, list: &List, path: &Path, old: &Value, want: &[Value], dry: bool) -> Result<Value, String> {
    let text = ctx.view.read(path)?;
    let doc = text.as_deref().map(|t| list_text::read(path, t)).transpose()?.unwrap_or(json!({}));
    let keys: Vec<_> = list.keys.iter().map(|s| s.to_string()).collect();
    let (mut depth, mut values) =
        array(&doc, &keys).ok_or_else(|| format!("{} needs a list at {}", short(path), keys.join(".")))?;
    if text.is_none() {
        depth = 0;
    }
    let ours = old["added"].as_array().map(Vec::as_slice).unwrap_or_default();
    if ours.iter().all(|item| want.contains(item)) && want.iter().all(|item| list.present(&values, item)) {
        return Ok(old.clone());
    }
    let original = old["depth"].as_u64().map_or(depth, |v| v as usize).min(depth);
    let removed = remove(&mut values, &old["added"]);
    let mut added = Vec::new();
    for item in want {
        if !list.present(&values, item) {
            added.push(item.clone());
            values.push(item.clone());
        }
    }
    let mut next = doc.clone();
    assign(&mut next, &keys, values, original);
    if next != doc {
        let new = if original == 0 && next == json!({}) {
            None
        } else {
            Some(list_text::render(path, text.as_deref().unwrap_or_default(), list.keys, &next)?)
        };
        let verb = if dry { "would update" } else { "update" };
        ctx.say(format!("{verb} {} in {}", keys.join("."), short(path)));
        for entry in &removed {
            if !added.contains(&entry[1]) {
                ctx.raw(format!("- {}", entry[1]));
            }
        }
        for item in &added {
            if !removed.iter().any(|r| r[1] == *item) {
                ctx.raw(format!("+ {item}"));
            }
        }
        if !dry {
            match new {
                Some(new) => {
                    ctx.view.write(path, &new)?;
                    ctx.domain.lists.insert(
                        path.to_owned(),
                        json!({"path": keys, "depth": depth, "added": added, "removed": removed}),
                    );
                }
                None => ctx.view.remove(path)?,
            }
            ctx.log_change(path, "repo->device", "updated the list of skills to turn off");
        }
    }
    Ok(if added.is_empty() { Value::Null } else { json!({"added":added,"depth":original}) })
}

pub(crate) fn sync(ctx: &mut Ctx, agents: Option<&Agents>, dry: bool) -> Result<(), String> {
    let file = ctx.env.state.join("linked-skills.json");
    let mut saved = ctx.read_json(&file)?.unwrap_or(json!({}));
    let before = saved.clone();
    let saved = saved.as_object_mut().ok_or_else(|| format!("cannot read {}", short(&file)))?;
    let on = |id: &str| agents.is_some_and(|agents| agents.on(id));
    let stack = if on("cursor") || LISTS.iter().any(|l| l.agents.iter().any(|id| on(id))) {
        toml_json(&ctx.env.stack.stack_file())?
    } else {
        Value::Null
    };
    if on("cursor") && !offs(&stack, "cursor").is_empty() {
        ctx.say("Cursor has no file setting that turns off a skill, so the skills in skills.off stay on there");
    }
    for list in LISTS {
        let active: Vec<_> = list.agents.iter().copied().filter(|id| on(id)).collect();
        if agents.is_some() && active.is_empty() {
            continue;
        }
        let want = list.entries(&stack, &active);
        let path = list.settings(&ctx.env.home);
        let mut paths = vec![path.clone()];
        if list.id() == "opencode" {
            paths.push(path.with_extension(if path.ends_with("opencode.jsonc") { "json" } else { "jsonc" }));
        }
        for target in paths {
            let key = target.to_string_lossy().to_string();
            let old = saved.shift_remove(&key).unwrap_or_default();
            let entries = if path == target { want.as_slice() } else { &[] };
            if entries.is_empty() && old.is_null() {
                continue;
            }
            let next = match update(ctx, list, &target, &old, entries, dry) {
                Err(why) if agents.is_some() => {
                    ctx.say(format!("{why}, so the skills in skills.off can stay on there"));
                    old
                }
                done => done?,
            };
            if !next.is_null() {
                saved.insert(key, next);
            }
        }
    }
    if !dry && before.as_object() != Some(saved) {
        if saved.is_empty() {
            ctx.view.remove(&file)?;
        } else {
            ctx.write_json(&file, &Value::Object(saved.clone()))?;
        }
    }
    Ok(())
}

pub(crate) fn revert(path: &Path, data: &Value, skipped: &mut Vec<String>) {
    if let Err(why) = take_back(path, data) {
        skipped.push(why);
    }
}

fn take_back(path: &Path, data: &Value) -> Result<(), String> {
    let keys = json_paths::path_of(data);
    let text = fs::read_to_string(path).map_err(|_| format!("{} is gone", short(path)))?;
    let mut doc = list_text::read(path, &text)?;
    let (_, mut values) = array(&doc, &keys).ok_or_else(|| format!("{} changed after the apply", short(path)))?;
    let before = doc.clone();
    remove(&mut values, &data["added"]);
    for pair in data["removed"].as_array().into_iter().flatten().rev() {
        let at = pair[0].as_u64().unwrap_or_default() as usize;
        values.insert(at.min(values.len()), pair[1].clone());
    }
    let depth = data["depth"].as_u64().unwrap_or_default() as usize;
    assign(&mut doc, &keys, values, depth);
    if doc == before {
        return Ok(());
    }
    if depth == 0 && doc == json!({}) {
        return fs::remove_file(path).map_err(|e| e.to_string());
    }
    let keys: Vec<_> = keys.iter().map(String::as_str).collect();
    undo_files::write_text(path, &list_text::render(path, &text, &keys, &doc)?, None)
}
