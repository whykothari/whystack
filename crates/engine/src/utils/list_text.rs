use serde_json::{Value, json};
use std::ops::Range;
use std::path::Path;
use whystack_base::config_text;
use whystack_providers::plugins::{plain_json, set_line};
use whystack_stack::find_stack::short;

type Item = (Value, Range<usize>);

struct Member {
    name: String,
    start: usize,
    value: Range<usize>,
}

pub fn read(path: &Path, text: &str) -> Result<Value, String> {
    let doc = if config_text::is_toml(path) {
        config_text::parse(path, text)
    } else {
        plain_json(text).ok().and_then(|t| serde_json::from_str(&t).ok())
    };
    doc.filter(Value::is_object)
        .ok_or_else(|| format!("{} is not a valid settings file, so whystack leaves it", short(path)))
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

fn new_list(path: &Path, text: &str, key: &[&str], want: &Value) -> Option<String> {
    if config_text::is_toml(path) {
        return Some(set_line(text, key[0], key[1], Some(&want.to_string())));
    }
    let list = serde_json::to_string_pretty(want).ok()?.replace('\n', "\n  ");
    let clean = plain_json(text).ok()?;
    let mut out = text.to_string();
    match members(&clean).last() {
        Some(last) => out.insert_str(last.value.end, &format!(",\n  \"{}\": {list}", key[0])),
        None => {
            let open = clean.find('{')? + 1;
            let end = if clean[open..].starts_with('}') { "\n" } else { "" };
            out.insert_str(open, &format!("\n  \"{}\": {list}{end}", key[0]));
        }
    }
    Some(out)
}

fn without_list(path: &Path, text: &str, key: &[&str], list: Range<usize>, keep_table: bool) -> Option<String> {
    let mut out = text.to_string();
    if config_text::is_toml(path) {
        if keep_table {
            let start = text[..list.start].rfind('\n').map_or(0, |n| n + 1);
            let end = text[list.end..].find('\n').map_or(text.len(), |n| list.end + n + 1);
            out.replace_range(start..end, "");
            return Some(out);
        }
        out.replace_range(list, "[]");
        return Some(set_line(&out, key[0], key[1], None));
    }
    let all = members(&plain_json(text).ok()?);
    let i = all.iter().position(|m| m.value == list)?;
    let range = match (i.checked_sub(1).map(|i| &all[i]), all.get(i + 1)) {
        (Some(before), _) => before.value.end..list.end,
        (None, Some(after)) => all[i].start..after.start,
        (None, None) => {
            let close = list.end + text[list.end..].len() - text[list.end..].trim_start().len();
            let end = if text[close..].starts_with('}') { close } else { list.end };
            text[..all[i].start].trim_end().len()..end
        }
    };
    out.replace_range(range, "");
    Some(out)
}

fn without_item(clean: &str, list: &Range<usize>, items: &[Item], i: usize) -> Range<usize> {
    let own = &items[i].1;
    match (items.get(i + 1), i.checked_sub(1)) {
        (Some((_, next)), _) => own.start..next.start,
        (None, Some(before)) => items[before].1.end..own.end,
        (None, None) => own.start..clean[own.end..list.end].find(',').map_or(own.end, |n| own.end + n + 1),
    }
}

fn insert(text: &mut String, list: &Range<usize>, items: &[Item], at: usize, item: &Value) {
    let Some(before) = at.checked_sub(1) else {
        let comma = if items.is_empty() { "" } else { ", " };
        let start = items.first().map_or(list.start + 1, |(_, first)| first.start);
        return text.insert_str(start, &format!("{item}{comma}"));
    };
    let last = &items[before].1;
    let from = before.checked_sub(1).map_or(list.start + 1, |i| items[i].1.end);
    let gap = text[from..last.start].trim_start_matches(',');
    let gap = if gap.contains('\n') && gap.trim().is_empty() { gap } else { " " };
    let new = format!(",{gap}{item}");
    text.insert_str(last.end, &new);
}

fn edit_list(path: &Path, text: &str, key: &[&str], want: &[Value]) -> Option<String> {
    let mut out = text.to_string();
    let mut kept = 0;
    loop {
        let (list, items) = find(path, &out, key)?;
        match items.get(kept) {
            Some((value, _)) if want.get(kept) == Some(value) => kept += 1,
            Some(_) => {
                let clean = if config_text::is_toml(path) { out.clone() } else { plain_json(&out).ok()? };
                out.replace_range(without_item(&clean, &list, &items, kept), "");
            }
            None => break,
        }
    }
    for (at, item) in want.iter().enumerate().skip(kept) {
        let (list, items) = find(path, &out, key)?;
        insert(&mut out, &list, &items, at, item);
    }
    Some(out)
}

pub fn render(path: &Path, text: &str, key: &[&str], want: &Value) -> Result<String, String> {
    let toml = config_text::is_toml(path);
    let list = key.iter().try_fold(want, |at, k| at.get(k));
    let new = match (find(path, text, key), list) {
        _ if text.trim().is_empty() && !toml => Some(config_text::render(path, want)),
        (Some(_), Some(Value::Array(list))) => edit_list(path, text, key, list),
        (Some((span, _)), None) => without_list(path, text, key, span, want.get(key[0]).is_some()),
        (None, Some(list)) => new_list(path, text, key, list),
        _ => Some(text.to_string()),
    };
    new.filter(|new| read(path, new).as_ref() == Ok(want))
        .ok_or_else(|| format!("whystack cannot change {} in {} safely", key.join("."), short(path)))
}
