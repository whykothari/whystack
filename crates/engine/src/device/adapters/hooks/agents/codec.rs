use super::*;
use whystack_stack::stack_files::text_of;

fn rename(raw: &mut Value, from: &str, to: &str) {
    if from != to
        && let Some(v) = raw.as_object_mut().and_then(|o| o.shift_remove(from))
    {
        raw[to] = v;
    }
}

fn flat_group(raw: &Value, command: &str, timeout: &str) -> Value {
    let mut handler = raw.clone();
    let matcher = handler.as_object_mut().unwrap().shift_remove("matcher");
    rename(&mut handler, command, "command");
    rename(&mut handler, timeout, "timeout");
    json!({"matcher":matcher,"hooks":[handler]})
}

impl Format {
    pub fn entries(self, doc: &Value, path: &Path, errors: &mut Errors) -> Vec<(Entry, Value)> {
        let mut out = vec![];
        let mut scan = |name: Option<&str>, events: &Value| {
            for (event, list) in events.as_object().into_iter().flatten() {
                let Some(groups) = list.as_array() else { continue };
                let page = self.page(event);
                for (g, original) in groups.iter().enumerate() {
                    let flat = matches!(self.shape, Shape::Flat(..)) && original.get("hooks").is_none();
                    if !flat && self.id == "cursor" {
                        continue;
                    }
                    let group = match self.shape {
                        Shape::Flat(command, timeout) if flat && original.is_object() => {
                            flat_group(original, command, timeout)
                        }
                        _ => original.clone(),
                    };
                    let mut extra = group.clone();
                    if let Some(obj) = extra.as_object_mut() {
                        obj.shift_remove("hooks");
                        obj.shift_remove("matcher");
                    }
                    for mut entry in errors.entries(path, &json!({page:[group]})) {
                        entry.group = g;
                        let raw = if flat { original } else { &entry.data["raw"] };
                        let native = json!({"event":event,"name":name,"flat":flat,"raw":raw,"extra":extra});
                        let shared = group["hooks"].as_array().is_some_and(|a| a.len() > 1);
                        let place = json!({"agent":self.id,"file":path,"group":g,"index":entry.index,"shared":shared,"native":native,"data":entry.data});
                        out.push((entry, place));
                    }
                }
            }
        };
        if matches!(self.shape, Shape::Named) {
            for (name, events) in doc.as_object().into_iter().flatten() {
                scan(Some(name), events);
            }
        } else {
            scan(None, &doc["hooks"]);
        }
        out
    }

    pub fn remove(self, doc: &mut Value, s: &Value) -> Result<(), String> {
        let native = &s["native"];
        let name = native["name"].as_str().unwrap_or("hooks");
        let event = text_of(native, "event")?;
        let hooks = doc.get_mut(name).ok_or("hook changed")?;
        let groups = hooks.get_mut(event).and_then(Value::as_array_mut).ok_or("event changed")?;
        let g = s["group"].as_u64().ok_or("missing group")? as usize;
        let group = groups.get_mut(g).ok_or("group changed")?;
        if native["flat"] == true {
            if *group != native["raw"] {
                return Err("hook changed, reload hooks".into());
            }
            groups.remove(g);
        } else {
            edit::remove_handler(groups, g, s)?;
        }
        if groups.is_empty() {
            hooks.as_object_mut().unwrap().shift_remove(event);
        }
        if matches!(self.shape, Shape::Named) && hooks.as_object().is_some_and(|o| o.is_empty()) {
            doc.as_object_mut().unwrap().shift_remove(name);
        }
        Ok(())
    }

    pub fn insert(self, doc: &mut Value, data: &Value, place: &Value) -> Result<(), String> {
        let native = &place["native"];
        let page = text_of(data, "event")?;
        let original = native["event"].as_str().filter(|e| self.page(e) == page);
        let event =
            original.or_else(|| self.event(page)).ok_or_else(|| format!("{} does not support {page}", self.id))?;
        let name = match self.shape {
            Shape::Named => native["name"].as_str().unwrap_or("whystack"),
            Shape::Flat(..) => {
                doc.as_object_mut().unwrap().entry("version").or_insert(json!(1));
                "hooks"
            }
            Shape::Grouped => "hooks",
        };
        let hooks = doc.as_object_mut().unwrap().entry(name).or_insert(json!({}));
        let groups = hooks
            .as_object_mut()
            .ok_or("invalid hooks")?
            .entry(event)
            .or_insert(json!([]))
            .as_array_mut()
            .ok_or("invalid hook event")?;
        let at = place["group"].as_u64().map_or(groups.len(), |g| g as usize).min(groups.len());
        let mut raw = data["raw"].clone();
        if let Shape::Flat(command, timeout) = self.shape
            && native["flat"] != false
        {
            let prior = &native["raw"];
            if place.get("saved").is_some() {
                raw = prior.clone();
            } else {
                if prior.is_null() || prior.get(command).is_some() {
                    rename(&mut raw, "command", command);
                }
                if prior.is_null() || prior.get("timeout").is_none() {
                    rename(&mut raw, "timeout", timeout);
                }
                if !data["matcher"].is_null() {
                    raw["matcher"] = data["matcher"].clone();
                }
                if command == "bash" && prior.is_null() && raw.get("type").is_none() {
                    raw["type"] = json!("command");
                }
                if command == "command" && prior.is_null() && raw["type"] == "command" {
                    raw.as_object_mut().unwrap().shift_remove("type");
                }
            }
            groups.insert(at, raw);
        } else {
            if native.is_null() && raw.get("type").is_none() {
                raw["type"] = json!("command");
            }
            let mut group = native["extra"].clone();
            group["hooks"] = json!([raw]);
            edit::insert_group(groups, group, data, place, at);
        }
        Ok(())
    }
}
