use super::*;
use std::ops::Range;

fn jsonc(text: &str) -> Option<String> {
    let mut bytes = text.as_bytes().to_vec();
    let mut i = 0;
    let mut previous = None;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                i += 1;
                while *bytes.get(i)? != b'"' {
                    i += if bytes[i] == b'\\' { 2 } else { 1 };
                }
            }
            b'/' => {
                let end = match bytes.get(i + 1)? {
                    b'/' => text[i..].find(['\r', '\n']).map_or(bytes.len(), |n| i + n),
                    b'*' => i + 4 + text[i + 2..].find("*/")?,
                    _ => return None,
                };
                bytes[i..end].fill(b' ');
                i = end;
                continue;
            }
            b'}' | b']' => {
                if let Some(at) = previous
                    && bytes[at] == b','
                {
                    bytes[at] = b' ';
                }
            }
            _ => {}
        }
        if !bytes[i].is_ascii_whitespace() {
            previous = Some(i);
        }
        i += 1;
    }
    String::from_utf8(bytes).ok()
}

pub fn read(path: &Path, text: &str) -> Result<Value, String> {
    let doc = if config_text::is_toml(path) {
        config_text::parse(path, text)
    } else {
        jsonc(text).and_then(|clean| serde_json::from_str(&clean).ok())
    };
    doc.filter(Value::is_object).ok_or_else(|| format!("{} is not a valid settings file", short(path)))
}

fn token(clean: &str, start: usize) -> Option<(Value, Range<usize>)> {
    let from = start + clean[start..].find(|c: char| !c.is_whitespace())?;
    let mut stream = serde_json::Deserializer::from_str(&clean[from..]).into_iter();
    let value = stream.next()?.ok()?;
    Some((value, from..from + stream.byte_offset()))
}

fn items(clean: &str, span: &Range<usize>) -> Option<Vec<Range<usize>>> {
    let mut found = Vec::new();
    let mut at = span.start + 1;
    while let Some((_, item)) = token(clean, at) {
        at = item.end + clean[item.end..].find([',', ']'])? + 1;
        found.push(item);
        if clean.as_bytes()[at - 1] == b']' {
            break;
        }
    }
    Some(found)
}

fn json_list(text: &str, key: &str, want: &Value) -> Option<String> {
    let clean = jsonc(text)?;
    let open = clean.find('{')? + 1;
    let mut i = open;
    let mut out = text.to_string();
    while let Some((name, at)) = token(&clean, i) {
        let (_, span) = token(&clean, at.end + clean[at.end..].find(':')? + 1)?;
        let next = span.end + clean[span.end..].find([',', '}'])?;
        let last = clean.as_bytes()[next] == b'}';
        if name == key && !want.is_null() {
            edit_array(&mut out, &clean, span.clone(), &items(&clean, &span)?, want)?;
            return Some(out);
        }
        if name == key {
            let start = if text[i..at.start].trim().is_empty() { i } else { at.start };
            let gone = match (last, i > open) {
                (false, _) => start..next + 1,
                (true, true) => i - 1..span.end,
                (true, false) => start..next,
            };
            out.replace_range(gone, "");
            return Some(out);
        }
        if last {
            break;
        }
        i = next + 1;
    }
    let end = if clean[open..].trim_start().starts_with('}') { "\n" } else { "," };
    out.insert_str(open, &format!("\n  \"{key}\": {want}{end}"));
    Some(out)
}

fn edit_array(out: &mut String, clean: &str, span: Range<usize>, items: &[Range<usize>], want: &Value) -> Option<()> {
    let values = want.as_array()?;
    let mut end = span.start + 1;
    let mut body = String::new();
    for (i, item) in items.iter().enumerate() {
        let mut gap = out[end..item.start].to_string();
        if i >= values.len() && i > 0 {
            let comma = clean[end..item.start].find(',')?;
            gap.remove(comma);
            if gap.trim().is_empty() {
                gap.clear();
            }
        }
        body.push_str(&gap);
        if let Some(value) = values.get(i) {
            if serde_json::from_str::<Value>(&clean[item.clone()]).ok().as_ref() == Some(value)
                || toml::de::DeValue::parse(&out[item.clone()])
                    .ok()
                    .and_then(|v| v.get_ref().as_str().map(String::from))
                    .as_deref()
                    .is_some_and(|s| value == s)
            {
                body.push_str(&out[item.clone()]);
            } else {
                body.push_str(&value.to_string());
            }
        }
        end = item.end;
    }
    for (i, value) in values.iter().enumerate().skip(items.len()) {
        if i > 0 {
            body.push_str(", ");
        }
        body.push_str(&value.to_string());
    }
    let mut tail = out[end..span.end - 1].to_string();
    if values.is_empty()
        && !items.is_empty()
        && let Some(at) = tail.find(',')
    {
        tail.remove(at);
    }
    body.push_str(&tail);
    out.replace_range(span.start + 1..span.end - 1, &body);
    Some(())
}

fn toml_list(text: &str, table: &str, key: &str, want: &Value) -> Option<String> {
    let doc = toml::de::DeTable::parse(text).ok()?;
    let found = doc.get_ref().iter().find(|(k, _)| k.get_ref() == table).and_then(|(_, v)| v.get_ref().as_table());
    let list = found.and_then(|t| t.iter().find(|(k, _)| k.get_ref() == key));
    let value = &want[table][key];
    let mut out = text.to_string();
    match list {
        Some((_, list)) if !value.is_null() => {
            let items: Vec<_> = list.get_ref().as_array()?.iter().map(|v| v.span()).collect();
            edit_array(&mut out, text, list.span(), &items, value)?;
        }
        Some((name, list)) if want[table].is_object() => {
            let start = text[..name.span().start].rfind('\n').map_or(0, |n| n + 1);
            let end = text[list.span().end..].find('\n').map_or(text.len(), |n| list.span().end + n + 1);
            out.replace_range(start..end, "");
        }
        _ => {
            let line = (!value.is_null()).then(|| value.to_string());
            out = whystack_providers::plugins::set_line(text, table, key, line.as_deref());
        }
    }
    Some(out)
}

pub fn render(path: &Path, text: &str, keys: &[String], want: &Value) -> Result<String, String> {
    let new = match keys {
        _ if text.is_empty() => Some(config_text::render(path, want)),
        [table, key] => toml_list(text, table, key, want),
        [key] => json_list(text, key, &want[key]),
        _ => None,
    };
    new.filter(|new| read(path, new).as_ref() == Ok(want))
        .ok_or_else(|| format!("cannot change the skill list in {} safely", short(path)))
}
