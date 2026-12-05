use super::*;

pub fn take_secrets(server: &mut Server) -> Map<String, Value> {
    let mut found = Map::new();
    let mut take = |map: &mut Map<String, Value>| {
        for field in ["headers", "env"] {
            let Some(values) = map.get_mut(field).and_then(Value::as_object_mut) else {
                continue;
            };
            for (key, value) in values.iter_mut() {
                let Some(text) = value
                    .as_str()
                    .filter(|t| !t.is_empty() && !only_reference(t))
                else {
                    continue;
                };
                let entry = found.entry(field).or_insert_with(|| json!({}));
                entry[key] = json!(text);
                *value = json!("");
            }
        }
        if let Some(helper) = map
            .get_mut("headersHelper")
            .filter(|h| h.as_str().is_some_and(|t| !t.is_empty()))
        {
            found.insert("headersHelper".into(), helper.clone());
            *helper = json!("");
        }
        if let Some(args) = map
            .get_mut("args")
            .filter(|a| a.as_array().is_some_and(|a| !a.is_empty()))
        {
            found.insert("args".into(), args.clone());
            *args = json!([]);
        }
        if let Some(url) = map.get_mut("url")
            && let Some(text) = url.as_str().map(str::to_string)
        {
            let kept = crate::mcp_servers::disk_url(&text);
            if kept != text {
                found.insert("url".into(), json!(text));
                *url = json!(kept);
            }
        }
        if let Some(meta) = map
            .get_mut("oauth")
            .and_then(Value::as_object_mut)
            .and_then(|o| o.get_mut("authServerMetadataUrl"))
            && let Some(text) = meta.as_str().map(str::to_string)
        {
            let kept = crate::mcp_servers::disk_url(&text);
            if kept != text {
                found.insert("oauth".into(), json!({ "authServerMetadataUrl": text }));
                *meta = json!(kept);
            }
        }
    };
    take(server);
    if let Some(definition) = server.get_mut("definition").and_then(Value::as_object_mut) {
        take(definition);
    }
    found
}

pub fn only_reference(text: &str) -> bool {
    let inner = text
        .strip_prefix("Bearer ")
        .unwrap_or(text)
        .strip_prefix("${")
        .and_then(|rest| rest.strip_suffix('}'));
    let plain = |name: &str| {
        name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    inner.is_some_and(|name| match name.strip_prefix("input:") {
        Some(id) => {
            !id.is_empty()
                && id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c))
        }
        None => plain(name),
    })
}

pub fn redact(agent: &str, name: &str, mut server: Server, before: Option<&Value>) -> Server {
    let original = server.clone();
    let mut found = take_secrets(&mut server);
    let account = format!("{agent}/{name}");
    let old_marks = server.get("secrets").cloned();
    if let Some(marks) = old_marks.as_ref().filter(|_| !found.is_empty()) {
        if server.get("kept") != Some(&json!(true)) || keychain_save_failed() {
            return original;
        }
        let cached = STORED
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .as_ref()
            .and_then(|s| s.get(&account).cloned());
        let Some(old) = cached
            .or_else(|| whystack_base::secret_store::get(SECRETS, &account))
            .and_then(|text| serde_json::from_str::<Map<String, Value>>(&text).ok())
        else {
            return original;
        };
        let new_marks = marks_of(&found);
        let merged = join_secrets(old, std::mem::take(&mut found));
        let text = Value::Object(merged).to_string();
        if let Err(e) = whystack_base::secret_store::set(SECRETS, &account, &text) {
            if e == whystack_base::secret_store::SetError::Failed {
                set_keychain_save_failed(true);
            }
            return original;
        }
        let mut all = marks.as_object().cloned().unwrap_or_default();
        merge_marks(&mut all, &new_marks);
        STORED
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get_or_insert_with(HashMap::new)
            .insert(account, text);
        server.insert("secrets".into(), Value::Object(all));
        server.insert("kept".into(), json!(true));
        return server;
    }
    if found.is_empty() {
        if !server.contains_key("secrets")
            && before.is_some_and(|b| b.get("kept") == Some(&json!(true)))
        {
            whystack_base::secret_store::delete(SECRETS, &account);
            if let Some(stored) = STORED.lock().unwrap_or_else(|p| p.into_inner()).as_mut() {
                stored.remove(&account);
            }
        }
        return server;
    }
    let mut names = marks_of(&found);
    if let Some(marks) = old_marks.as_ref().and_then(Value::as_object) {
        let mut all = marks.clone();
        merge_marks(&mut all, &names);
        names = all;
    }
    let secret = Value::Object(found).to_string();
    let mut stored = STORED.lock().unwrap_or_else(|p| p.into_inner());
    let stored = stored.get_or_insert_with(HashMap::new);
    let mut too_long = false;
    let kept = stored.get(&account) == Some(&secret)
        || (!keychain_save_failed()
            && match whystack_base::secret_store::set(SECRETS, &account, &secret) {
                Ok(()) => {
                    stored.insert(account, secret);
                    true
                }
                Err(whystack_base::secret_store::SetError::TooLong) => {
                    too_long = true;
                    false
                }
                Err(whystack_base::secret_store::SetError::Failed) => {
                    set_keychain_save_failed(true);
                    false
                }
            });
    server.insert("secrets".into(), Value::Object(names));
    server.insert("kept".into(), json!(kept));
    if too_long {
        server.insert(
            "keptWhy".into(),
            json!("its secrets are too long for one Keychain item"),
        );
    }
    server
}

pub fn redact_stored(agent: &str, name: &str, copy: Server) -> Server {
    let out = redact(agent, name, copy.clone(), None);
    if out.get("kept") == Some(&json!(false)) && !copy.contains_key("secrets") {
        return copy;
    }
    out
}

pub fn moved_file() -> Result<PathBuf, String> {
    Ok(state_dir()?.join("mcp-secrets-moved"))
}

pub fn move_stored_secrets(all: &mut Map<String, Value>) -> bool {
    let mut left = false;
    for (agent, copies) in all.iter_mut() {
        for (name, server) in copies.as_object_mut().into_iter().flatten() {
            if let Some(copy) = server.as_object().cloned() {
                let mut out = redact_stored(agent, name, copy);
                *server = Value::Object(out.clone());
                left |= !take_secrets(&mut out).is_empty();
            }
        }
    }
    !left
}

pub fn join_secrets(mut old: Map<String, Value>, found: Map<String, Value>) -> Map<String, Value> {
    for (field, value) in found {
        match (old.get_mut(&field).and_then(Value::as_object_mut), value) {
            (Some(slot), Value::Object(values)) => slot.extend(values),
            (_, value) => {
                old.insert(field, value);
            }
        }
    }
    old
}

pub fn marks_of(found: &Map<String, Value>) -> Map<String, Value> {
    found
        .iter()
        .map(|(field, values)| match values.as_object() {
            Some(m) => (field.clone(), json!(m.keys().collect::<Vec<_>>())),
            None => (field.clone(), json!(true)),
        })
        .collect()
}

pub fn merge_marks(all: &mut Map<String, Value>, new: &Map<String, Value>) {
    for (field, mark) in new {
        let joined = match (all.get(field), mark) {
            (Some(Value::Bool(true)), _) | (_, Value::Bool(true)) => json!(true),
            (Some(Value::Array(a)), Value::Array(b)) => {
                let mut keys = a.clone();
                keys.extend(b.iter().filter(|k| !a.contains(k)).cloned());
                Value::Array(keys)
            }
            _ => mark.clone(),
        };
        all.insert(field.clone(), joined);
    }
}

pub fn restore(from: &str, name: &str, mut server: Server) -> Result<Server, String> {
    let Some(names) = server.shift_remove("secrets") else {
        return Ok(server);
    };
    let kept = server.shift_remove("kept") == Some(json!(true));
    server.shift_remove("keptWhy");
    let lost = || {
        format!(
            "the page kept no copy of the secrets of {name}, such as its headers, env values, or arguments; add it again in {from}"
        )
    };
    if !kept {
        return Err(lost());
    }
    let values: Value = whystack_base::secret_store::get(SECRETS, &format!("{from}/{name}"))
        .and_then(|text| serde_json::from_str(&text).ok())
        .ok_or_else(lost)?;
    let missing = names
        .as_object()
        .into_iter()
        .flatten()
        .find_map(|(field, keys)| {
            if keys == &json!(true) {
                return values.get(field).is_none().then(|| field.clone());
            }
            keys.as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .find(|k| values[field.as_str()].get(*k).is_none())
                .map(|k| format!("{field} {k}"))
        });
    if let Some(what) = missing {
        return Err(format!(
            "the Keychain item of {name} lacks its secret {what}, so the page does not turn it on; add it again in {from}"
        ));
    }
    let fill = |map: &mut Map<String, Value>| {
        for (field, keys) in names.as_object().into_iter().flatten() {
            if keys == &json!(true) {
                if let (Some(value), Some(slot)) = (values.get(field), map.get_mut(field)) {
                    *slot = value.clone();
                }
                continue;
            }
            for key in keys
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                let (Some(value), Some(slot)) = (
                    values[field.as_str()].get(key),
                    map.get_mut(field).and_then(|f| f.get_mut(key)),
                ) else {
                    continue;
                };
                *slot = value.clone();
            }
        }
    };
    fill(&mut server);
    if let Some(definition) = server.get_mut("definition").and_then(Value::as_object_mut) {
        fill(definition);
    }
    Ok(server)
}

pub fn keychain_holds(agent: &str, name: &str, live: &Server) -> bool {
    let want = take_secrets(&mut live.clone());
    if want.is_empty() {
        return true;
    }
    let account = format!("{agent}/{name}");
    let read = || {
        whystack_base::secret_store::get(SECRETS, &account)
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
    };
    if read().is_some_and(|item| holds(&item, &want)) {
        return true;
    }
    let mut item = read()
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    item = join_secrets(item, want.clone());
    whystack_base::secret_store::set(SECRETS, &account, &Value::Object(item).to_string()).is_ok()
        && read().is_some_and(|item| holds(&item, &want))
}

pub fn holds(item: &Value, want: &Map<String, Value>) -> bool {
    want.iter().all(|(field, value)| match value.as_object() {
        Some(values) => values
            .iter()
            .all(|(k, v)| item[field.as_str()].get(k) == Some(v)),
        None => item.get(field) == Some(value),
    })
}

pub fn lost_secrets(server: &Server) -> bool {
    server.contains_key("secrets") && server.get("kept") != Some(&json!(true))
}

pub fn app_managed(server: &Server) -> bool {
    let local = server
        .get("url")
        .and_then(Value::as_str)
        .is_some_and(|url| is_local_host(&url_host(url)));
    let in_app = server
        .get("command")
        .and_then(Value::as_str)
        .is_some_and(|command| {
            let user_apps = home().map(|h| h.join("Applications").display().to_string() + "/");
            command.starts_with("/Applications/")
                || command.contains(".app/Contents/")
                || user_apps.is_some_and(|dir| command.starts_with(&dir))
        });
    local || in_app
}
