use super::*;
use crate::staged_files::{self, Edit};
use std::ops::Range;
use whystack_base::config_text;
use whystack_projects::files::no_link_at;
use whystack_providers::plugins::{plain_json, read_config, set_line};
use whystack_stack::find_stack::short;

type Item = (Value, Range<usize>);

struct Member {
    name: String,
    start: usize,
    value: Range<usize>,
}

fn broken(path: &Path) -> String {
    format!("{} is not a valid settings file, so whystack leaves it", short(path))
}

fn read(path: &Path, text: &str) -> Result<Value, String> {
    let doc = if config_text::is_toml(path) {
        config_text::parse(path, text)
    } else {
        plain_json(text).ok().and_then(|t| serde_json::from_str(&t).ok())
    };
    doc.filter(Value::is_object).ok_or_else(|| broken(path))
}

fn token(clean: &str, start: usize) -> Option<Item> {
    let from = start + clean[start..].find(|c: char| !c.is_whitespace())?;
    let mut stream = serde_json::Deserializer::from_str(&clean[from..]).into_iter();
    let value = stream.next()?.ok()?;
    Some((value, from..from + stream.byte_offset()))
}

fn members(clean: &str) -> Vec<Member> {
    let mut found = Vec::new();
    let mut at = clean.find('{').map_or(clean.len(), |i| i + 1);
    while let Some((Value::String(name), key)) = token(clean, at) {
        let Some(colon) = clean[key.end..].find(':') else { break };
        let Some((_, value)) = token(clean, key.end + colon + 1) else { break };
        at = value.end;
        found.push(Member { name, start: key.start, value });
        match clean[at..].find([',', '}']) {
            Some(i) if clean.as_bytes()[at + i] == b',' => at += i + 1,
            _ => break,
        }
    }
    found
}

fn json_items(clean: &str, list: &Range<usize>) -> Vec<Item> {
    let mut found = Vec::new();
    let mut at = list.start + 1;
    while let Some((value, span)) = token(clean, at) {
        at = span.end;
        found.push((value, span));
        match clean[at..list.end].find([',', ']']) {
            Some(i) if clean.as_bytes()[at + i] == b',' => at += i + 1,
            _ => break,
        }
    }
    found
}

fn find(path: &Path, text: &str, key: &[&str]) -> Option<(Range<usize>, Vec<Item>)> {
    if config_text::is_toml(path) {
        let doc = toml::de::DeTable::parse(text).ok()?;
        let (_, table) = doc.get_ref().iter().find(|(k, _)| k.get_ref() == key[0])?;
        let list = table.get_ref().get(key[1])?;
        let items = list.get_ref().as_array()?.iter();
        let items = items.filter_map(|v| Some((json!(v.get_ref().as_str()?), v.span()))).collect();
        return Some((list.span(), items));
    }
    let clean = plain_json(text).ok()?;
    let list = members(&clean).into_iter().find(|m| m.name == key[0])?.value;
    let items = json_items(&clean, &list);
    Some((list, items))
}

fn values(doc: &Value, key: &[&str]) -> Option<Value> {
    key.iter().try_fold(doc, |at, k| at.get(k)).cloned()
}

fn rest(mut doc: Value, key: &[&str]) -> Value {
    let whole = doc.as_object_mut();
    if let ([table, name], Some(whole)) = (key, whole) {
        let empty = whole.get_mut(*table).and_then(Value::as_object_mut).is_some_and(|t| {
            t.shift_remove(*name);
            t.is_empty()
        });
        if empty {
            whole.shift_remove(*table);
        }
    } else if let Some(whole) = doc.as_object_mut() {
        whole.shift_remove(key[0]);
    }
    doc
}

fn checked(path: &Path, old: &str, new: String, key: &[&str], want: &[Value]) -> Result<String, String> {
    let after = read(path, &new)?;
    let list = values(&after, key).unwrap_or(json!([]));
    if list != json!(want) || rest(after, key) != rest(read(path, old)?, key) {
        return Err(format!("whystack cannot change {} in {} safely", key.join("."), short(path)));
    }
    Ok(new)
}

fn start<'a>(path: &Path, text: &'a str) -> &'a str {
    if text.trim().is_empty() && !config_text::is_toml(path) { "{}\n" } else { text }
}

fn current(path: &Path, text: &str, key: &[&str]) -> Result<Vec<Value>, String> {
    match values(&read(path, text)?, key) {
        None => Ok(Vec::new()),
        Some(Value::Array(list)) => Ok(list),
        Some(_) => Err(format!("{} in {} is not a list", key.join("."), short(path))),
    }
}

fn new_list(path: &Path, text: &str, key: &[&str], item: &Value) -> String {
    if config_text::is_toml(path) {
        return set_line(text, key[0], key[1], Some(&format!("[{item}]")));
    }
    let list = serde_json::to_string_pretty(&json!([item])).unwrap_or_default().replace('\n', "\n  ");
    let clean = plain_json(text).unwrap_or_default();
    let mut out = text.to_string();
    match members(&clean).last() {
        Some(last) => out.insert_str(last.value.end, &format!(",\n  \"{}\": {list}", key[0])),
        None => {
            let open = clean.find('{').map_or(0, |i| i + 1);
            let end = if clean[open..].starts_with('}') { "\n" } else { "" };
            out.insert_str(open, &format!("\n  \"{}\": {list}{end}", key[0]));
        }
    }
    out
}

pub fn add(path: &Path, text: &str, key: &[&str], item: Value) -> Result<String, String> {
    let text = start(path, text);
    let mut want = current(path, text, key)?;
    if want.contains(&item) {
        return Ok(text.to_string());
    }
    let new = match find(path, text, key) {
        None => new_list(path, text, key, &item),
        Some((list, items)) => {
            let mut out = text.to_string();
            match items.last() {
                None => out.insert_str(list.start + 1, &item.to_string()),
                Some((_, last)) => {
                    let before = items.len().checked_sub(2).map_or(list.start + 1, |i| items[i].1.end);
                    let gap = text[before..last.start].trim_start_matches(',');
                    let gap = if gap.contains('\n') && gap.trim().is_empty() { gap } else { " " };
                    out.insert_str(last.end, &format!(",{gap}{item}"));
                }
            }
            out
        }
    };
    want.push(item);
    checked(path, text, new, key, &want)
}

fn without_list(path: &Path, text: &str, key: &[&str], list: Range<usize>) -> String {
    let mut out = text.to_string();
    if config_text::is_toml(path) {
        if !text[list.clone()].contains('\n') {
            return set_line(text, key[0], key[1], None);
        }
        out.replace_range(list, "[]");
        return out;
    }
    let all = members(&plain_json(text).unwrap_or_default());
    let Some(i) = all.iter().position(|m| m.value == list) else { return out };
    let range = match (i.checked_sub(1).map(|i| &all[i]), all.get(i + 1)) {
        (Some(before), _) => before.value.end..list.end,
        (None, Some(after)) => all[i].start..after.start,
        (None, None) => text[..all[i].start].trim_end().len()..list.end,
    };
    out.replace_range(range, "");
    match out.trim() {
        "{\n}" => "{}\n".into(),
        _ => out,
    }
}

pub fn drop(path: &Path, text: &str, key: &[&str], gone: impl Fn(&Value) -> bool) -> Result<String, String> {
    let text = start(path, text);
    let had = current(path, text, key)?;
    let want: Vec<Value> = had.iter().filter(|v| !gone(v)).cloned().collect();
    let Some((list, mut items)) = find(path, text, key).filter(|_| want.len() < had.len()) else {
        return Ok(text.to_string());
    };
    if want.is_empty() {
        return checked(path, text, without_list(path, text, key, list), key, &want);
    }
    let mut out = text.to_string();
    while let Some(i) = items.iter().rposition(|(value, _)| gone(value)) {
        let range = match items.get(i + 1) {
            Some((_, next)) => items[i].1.start..next.start,
            None => items[i - 1].1.end..items[i].1.end,
        };
        let size = range.len();
        out.replace_range(range, "");
        items.remove(i);
        for (_, span) in items.iter_mut().skip(i) {
            *span = span.start - size..span.end - size;
        }
    }
    checked(path, text, out, key, &want)
}

pub fn save(
    project: Option<&Path>,
    path: &Path,
    note: &str,
    change: impl FnOnce(&str) -> Result<String, String>,
) -> Result<(), String> {
    if let Some(dir) = project {
        no_link_at(dir, path)?;
    }
    let old = read_config(path)?;
    let new = change(&old)?;
    if new == old || old.is_empty() && matches!(new.trim(), "" | "{}") {
        return Ok(());
    }
    let (edit, mode) = match project {
        Some(dir) => (Edit::project(HISTORY, dir, note), 0o644),
        None => (Edit::computer(HISTORY, note), 0o600),
    };
    staged_files::save(edit.write(path, &new, mode))
}
