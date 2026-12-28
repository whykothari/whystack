use super::*;
use changes::Changes;
use live::Live;
use save::AGENTS;
use whystack_stack::stack_files::{parse, text_of};

const OFF_FILE: &str = ".whystack/hooks-off.toml";

pub(super) fn off_file(home: &Path, project: Option<&Path>) -> PathBuf {
    project.map_or_else(|| home.join(OFF_FILE), |dir| dir.join(".whystack/config.toml"))
}

fn sources(item: &Value) -> impl DoubleEndedIterator<Item = &Value> {
    item["_sources"].as_array().into_iter().flatten()
}

pub(super) fn remove(c: &mut Changes, s: &Value) -> Result<(), String> {
    let path = Path::new(text_of(s, "file")?);
    let event = text_of(&s["data"], "event")?;
    c.edit(path, |doc| {
        if let Some(format) = agents::get(text_of(s, "agent")?) {
            return format.remove(doc, s);
        }
        let doc = if s["source"] == "stack" { &mut doc[text_of(s, "agent")?] } else { doc };
        let hooks = if doc.get("hooks").is_some() { &mut doc["hooks"] } else { doc };
        let groups = hooks.get_mut(event).and_then(Value::as_array_mut).ok_or("event changed")?;
        let g = s["group"].as_u64().ok_or("missing group")? as usize;
        remove_handler(groups, g, s)?;
        if groups.is_empty() {
            hooks.as_object_mut().unwrap().remove(event);
        }
        Ok(())
    })
}

pub(super) fn remove_handler(groups: &mut Vec<Value>, g: usize, s: &Value) -> Result<(), String> {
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
    Ok(())
}

pub(super) fn insert(c: &mut Changes, agent: &str, file: &Path, data: &Value, place: &Value) -> Result<(), String> {
    let event = text_of(data, "event")?;
    c.edit(file, |doc| {
        if let Some(format) = agents::get(agent) {
            return format.insert(doc, data, place);
        }
        let empty = doc.as_object().is_some_and(serde_json::Map::is_empty);
        let hooks = if doc.get("hooks").is_some() || agent == "claude" || empty { &mut doc["hooks"] } else { doc };
        if hooks.is_null() {
            *hooks = json!({});
        }
        let groups = hooks
            .as_object_mut()
            .ok_or("invalid hooks")?
            .entry(event)
            .or_insert(json!([]))
            .as_array_mut()
            .ok_or("invalid event")?;
        let group = json!({"hooks":[data["raw"]]});
        let at = place["group"].as_u64().map_or(groups.len(), |n| n as usize).min(groups.len());
        insert_group(groups, group, data, place, at);
        Ok(())
    })
}

pub(super) fn insert_group(groups: &mut Vec<Value>, mut group: Value, data: &Value, place: &Value, at: usize) {
    if !data["matcher"].is_null() {
        group["matcher"] = data["matcher"].clone();
    }
    if place["shared"] == true
        && let Some(prior) = groups.get_mut(at)
        && prior["matcher"] == data["matcher"]
        && let Some(list) = prior.get_mut("hooks").and_then(Value::as_array_mut)
    {
        let i = place["index"].as_u64().map_or(list.len(), |n| n as usize);
        list.insert(i.min(list.len()), data["raw"].clone());
    } else {
        groups.insert(at, group);
    }
}

fn saved_list(
    c: &mut Changes,
    file: &Path,
    f: impl FnOnce(&mut Vec<Value>) -> Result<(), String>,
) -> Result<(), String> {
    c.edit(file, |doc| {
        if doc["hooks"].is_null() {
            doc["hooks"] = json!({});
        }
        let hooks = doc["hooks"].as_object_mut().ok_or("invalid saved hooks")?;
        f(hooks.entry("off").or_insert(json!([])).as_array_mut().ok_or("invalid hooks.off")?)
    })
}

fn forget(c: &mut Changes, file: &Path, s: &Value) -> Result<(), String> {
    saved_list(c, file, |list| {
        let index = list.iter().position(|v| v == &s["saved"]).ok_or("saved hook changed")?;
        list.remove(index);
        Ok(())
    })?;
    c.edit(file, |doc| {
        let hooks = doc["hooks"].as_object_mut().ok_or("invalid saved hooks")?;
        if hooks["off"].as_array().is_some_and(Vec::is_empty) {
            hooks.shift_remove("off");
        }
        Ok(())
    })
}

pub(super) fn switch(
    c: &mut Changes,
    home: &Path,
    item: &Value,
    agents: &[&str],
    on: bool,
    live: &mut Vec<Live>,
) -> Result<(), String> {
    let project = item["project"].as_str().map(Path::new);
    let config = off_file(home, project);
    for s in sources(item).rev() {
        if !agents.contains(&text_of(s, "agent")?) {
            continue;
        }
        if let Some(key) = s["key"].as_str() {
            live.push(Live::Entry { key: key.to_owned(), on });
            continue;
        }
        if s.get("saved").is_some() != on {
            continue;
        }
        let data = &s["data"];
        let file = Path::new(text_of(s, "file")?);
        if on {
            insert(c, text_of(s, "agent")?, file, data, s)?;
            forget(c, &config, s)?;
        } else {
            remove(c, s)?;
            saved_list(c, &config, |list| {
                let mut saved = json!({"file":file,"event":data["event"],"raw":data["raw"],"group":s["group"],"index":s["index"],"shared":s["shared"]});
                if !data["matcher"].is_null() {
                    saved["matcher"] = data["matcher"].clone();
                }
                if s["native"].is_object() {
                    saved.as_object_mut().unwrap().shift_remove("raw");
                    saved["encoded"] = json!(json!({"raw":data["raw"],"native":s["native"]}).to_string());
                }
                list.push(saved);
                Ok(())
            })?;
        }
    }
    for agent in agents.iter().filter(|a| on && !sources(item).any(|s| s["agent"] == ***a)) {
        let events = checks::supported(&item["entries"], agent);
        let events = events.as_array().filter(|list| project.is_none() && !list.is_empty());
        for data in events.ok_or_else(|| format!("this hook cannot be set up in {agent}"))? {
            insert(c, agent, &device_file(home, agent), data, &Value::Null)?;
        }
    }
    Ok(())
}

pub(super) fn device_file(home: &Path, agent: &str) -> PathBuf {
    if let Some(format) = agents::get(agent) {
        return home.join(format.home);
    }
    if agent == "claude" { Claude.settings(home) } else { Codex.settings(home).with_file_name("hooks.json") }
}

pub(super) fn delete(c: &mut Changes, home: &Path, item: &Value) -> Result<(), String> {
    let config = off_file(home, item["project"].as_str().map(Path::new));
    for s in sources(item).rev() {
        if s.get("saved").is_some() { forget(c, &config, s)? } else { remove(c, s)? }
    }
    Ok(())
}

fn one_entry(errors: &mut Errors, file: &Path, text: &str) -> Result<Entry, String> {
    save::validate(text)?;
    let mut list = errors.entries(file, &parse(text)?["hooks"]);
    match list.pop() {
        Some(entry) if list.is_empty() => Ok(entry),
        _ => Err("keep one hook in this file".into()),
    }
}

pub(super) fn text(c: &mut Changes, item: &Value, text: &str) -> Result<String, String> {
    let file = Path::new(text_of(item, "file")?);
    let entry = one_entry(&mut Errors::default(), file, text)?;
    if sources(item).any(|s| s.get("saved").is_some()) {
        return Err("turn this hook on before you change it".into());
    }
    for s in sources(item).rev() {
        remove(c, s)?;
        let same = s["data"]["event"] == entry.data["event"];
        let mut place = s.clone();
        if s["data"]["matcher"] != entry.data["matcher"] {
            place["shared"] = json!(false);
        }
        insert(
            c,
            text_of(s, "agent")?,
            Path::new(text_of(s, "file")?),
            &entry.data,
            if same || s["native"].is_object() { &place } else { &Value::Null },
        )?;
    }
    let project = item["project"].as_str().map(Path::new);
    Ok(sha256(entry.key(text_of(item, "source")?, project).as_bytes()))
}

pub(super) fn script(c: &mut Changes, item: &Value, path: &str, text: &str) -> Result<(), String> {
    let list = item["scripts"].as_array().into_iter().flatten();
    if !list.clone().any(|s| s["path"] == path && s["text"].is_string()) {
        return Err("this file is not a script of the hook".into());
    }
    let file = Path::new(path).canonicalize().map_err(|e| format!("{path}: {e}"))?;
    *c.text(&file)? = text.to_owned();
    Ok(())
}

pub(super) fn enabled(item: &Value) -> Vec<&'static str> {
    let live = |agent: &&str| {
        item["agents"][*agent] != "off" && sources(item).any(|s| s["agent"] == **agent && s.get("saved").is_none())
    };
    AGENTS.into_iter().filter(live).collect()
}
