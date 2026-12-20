use serde_json::json;
use std::collections::BTreeMap;
use whystack_base::toml_text::{parse, quote};

pub(in crate::device::adapters) fn update(
    text: &mut String,
    records: BTreeMap<String, (String, Option<String>)>,
) -> Result<(), String> {
    let mut expected = parse(text)?;
    let mut pending = BTreeMap::new();
    for (key, (hash, bundle)) in records {
        let mut fields = BTreeMap::from([("trusted_hash", hash)]);
        if let Some(bundle) = bundle {
            fields.insert("trusted_content_hash", bundle);
        }
        let mut at = &mut expected;
        for k in ["hooks", "state", &key] {
            at = at.as_object_mut().ok_or("invalid Codex hook state")?.entry(k).or_insert(json!({}));
        }
        for (&field, value) in &fields {
            at.as_object_mut().ok_or("invalid Codex hook record")?.insert(field.into(), json!(value));
        }
        pending.insert(key, fields);
    }
    let mut output = String::new();
    let mut lines = text.split_inclusive('\n').peekable();
    while let Some(line) = lines.next() {
        output.push_str(line);
        if !line.trim_start().starts_with('[') {
            continue;
        }
        let Ok(table) = parse(line) else { continue };
        let Some(key) = table["hooks"]["state"].as_object().and_then(|m| m.keys().next()) else { continue };
        let Some(mut fields) = pending.remove(key) else { continue };
        while let Some(&line) = lines.peek() {
            if line.trim_start().starts_with('[') {
                break;
            }
            lines.next();
            if let Some((left, right)) = line.split_once('=')
                && let Some(hash) = fields.remove(left.trim().trim_matches(['"', '\'']))
            {
                let old = right.trim_start();
                let quote_char =
                    old.chars().next().filter(|c| matches!(c, '"' | '\'')).ok_or("invalid trusted hash")?;
                let end = old[1..].find(quote_char).ok_or("invalid trusted hash")? + 2;
                output.push_str(&line[..line.len() - old.len()]);
                output.push_str(&quote(&hash));
                output.push_str(&old[end..]);
            } else {
                output.push_str(line);
            }
        }
        append(&mut output, fields);
    }
    for (key, fields) in pending {
        if !output.is_empty() && !output.ends_with('\n') {
            output.push('\n');
        }
        output.push_str(&format!("[hooks.state.{}]\n", quote(&key)));
        append(&mut output, fields);
    }
    if parse(&output)? != expected {
        return Err("cannot safely edit Codex trust tables".into());
    }
    *text = output;
    Ok(())
}

fn append(output: &mut String, fields: BTreeMap<&str, String>) {
    for (key, value) in fields {
        if !output.ends_with('\n') {
            output.push('\n');
        }
        output.push_str(&format!("{key} = {}\n", quote(&value)));
    }
}
