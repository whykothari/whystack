use crate::stack_files::{parse, save, stack_lock, text_of};
use crate::agent_settings::{STACK_FILE, stack_file};
use crate::text_checks::header;
use serde_json::{Value, json};

pub const BLOCKS: [&str; 2] = ["claude.hooks", "codex.hooks"];

pub fn block(text: &str, prefix: &str) -> Result<Option<(usize, usize)>, String> {
    let in_block = |name: &str| name == prefix || name.starts_with(&format!("{prefix}."));
    let mut at = 0;
    let (mut start, mut end) = (None, None);
    for line in text.split_inclusive('\n') {
        if let Some(name) = header(line) {
            match (in_block(name), start, end) {
                (true, None, _) => start = Some(at),
                (true, Some(_), Some(_)) => {
                    return Err(format!(
                        "the [{prefix}] tables are in more than one place in {STACK_FILE}"
                    ));
                }
                (false, Some(_), None) => end = Some(at),
                _ => {}
            }
        }
        at += line.len();
    }
    Ok(start.map(|s| (s, end.unwrap_or(text.len()))))
}

pub fn hooks_json() -> Result<String, String> {
    let (_, text) = stack_file()?;
    let mut out = serde_json::Map::new();
    for prefix in BLOCKS {
        let part = block(&text, prefix)?.map_or("", |(s, e)| &text[s..e]);
        out.insert(prefix.to_string(), json!(part.trim_end()));
    }
    Ok(Value::Object(out).to_string())
}

pub fn set_hooks_json(body: &str) -> Result<String, String> {
    let value = parse(body)?;
    let _lock = stack_lock()?;
    let prefix = text_of(&value, "block")?;
    let new_part = text_of(&value, "text")?.trim_end();
    if !BLOCKS.contains(&prefix) {
        return Err(format!("{prefix} is not a hooks block"));
    }
    let mut seen_header = false;
    for line in new_part.lines() {
        let trimmed = line.trim();
        if let Some(name) = header(line) {
            if name != prefix && !name.starts_with(&format!("{prefix}.")) {
                return Err(format!("[{name}] does not belong to [{prefix}]"));
            }
            seen_header = true;
        } else if !seen_header && !trimmed.is_empty() && !trimmed.starts_with('#') {
            return Err(format!("start with a [[{prefix}.<Event>]] table"));
        }
    }
    let (full, text) = stack_file()?;
    let insert = if new_part.is_empty() {
        String::new()
    } else {
        format!("{new_part}\n\n")
    };
    let new_text = match block(&text, prefix)? {
        Some((s, e)) => format!("{}{insert}{}", &text[..s], &text[e..]),
        None => {
            let harness = prefix.split('.').next().unwrap_or("");
            let at = text
                .match_indices('\n')
                .map(|(i, _)| i + 1)
                .find(|&i| {
                    header(text[i..].lines().next().unwrap_or(""))
                        .is_some_and(|n| n != harness && !n.starts_with(&format!("{harness}.")))
                        && text[..i].contains(&format!("[{harness}"))
                })
                .unwrap_or(text.len());
            let sep = if text[..at].ends_with("\n\n") || at == 0 {
                ""
            } else {
                "\n"
            };
            format!("{}{sep}{insert}{}", &text[..at], &text[at..])
        }
    };
    let new_text = if text.contains("\r\n") {
        new_text.replace("\r\n", "\n").replace('\n', "\r\n")
    } else {
        new_text
    };
    save(&full, STACK_FILE, &new_text)?;
    Ok(json!({ "ok": true }).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_hook_block() {
        let text = "[claude]\na = 1\n\n[[claude.hooks.PreToolUse]]\nm = \"x\"\n\n[[claude.hooks.PreToolUse.hooks]]\nc = \"y\"\n\n[codex]\n";
        let (s, e) = block(text, "claude.hooks").unwrap().unwrap();
        assert!(text[s..e].starts_with("[[claude.hooks.PreToolUse]]"));
        assert!(text[e..].starts_with("[codex]"));
        assert!(block(text, "codex.hooks").unwrap().is_none());
    }
}
