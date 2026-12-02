use super::*;

pub fn skill_off_json(body: &str) -> Result<String, String> {
    let value = parse(body)?;
    let _lock = stack_lock()?;
    let name = text_of(&value, "name")?;
    let table = text_of(&value, "table")?;
    let off = value["off"].as_bool().ok_or("off is missing")?;
    if !["skills", "claude.skills", "codex.skills"].contains(&table) {
        return Err(format!("{table} is not a skills table"));
    }
    if name.is_empty() || name.contains(['"', '\n', '\\']) {
        return Err("not a skill name".to_string());
    }
    let (full, text) = stack_file()?;
    let parsed: toml::Table = toml::from_str(&text).map_err(|e| e.to_string())?;
    let mut node = Some(&parsed);
    for part in table.split('.') {
        node = node.and_then(|t| t.get(part)).and_then(|v| v.as_table());
    }
    let mut list: Vec<String> = node
        .and_then(|t| t.get("off"))
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    list.retain(|item| item != name);
    if off {
        list.push(name.to_string());
        list.sort();
    }
    let new_text = set_off(&text, table, &list)?;
    save(&full, STACK_FILE, &new_text)?;
    Ok(json!({ "ok": true, "off": list }).to_string())
}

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

pub const BLOCKS: [&str; 2] = ["claude.hooks", "codex.hooks"];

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

pub fn top_file(path: &str) -> Result<(PathBuf, String), String> {
    let full = root()?.join(path);
    let text = fs::read_to_string(&full).map_err(|e| format!("cannot read {path}: {e}"))?;
    Ok((full, text))
}

pub const RESERVED_MODES: [&str; 1] = ["none"];

pub fn plugin_name_free(name: &str) -> Result<(), String> {
    for path in [CLAUDE_MARKETPLACE, CODEX_MARKETPLACE] {
        if plugin_names(path)?.iter().any(|n| n == name) {
            return Err(format!("{path} already has a plugin named {name}"));
        }
    }
    Ok(())
}

pub fn mode_name_free(name: &str) -> Result<(), String> {
    if RESERVED_MODES.contains(&name) {
        return Err(format!(
            "{name} is a word of whystack mode, so a mode cannot have that name"
        ));
    }
    let roles = stack()?.join("roles");
    for entry in fs::read_dir(&roles).into_iter().flatten().flatten() {
        let role = entry.file_name().to_string_lossy().into_owned();
        if role == name {
            return Err(format!("a role named {name} already exists"));
        }
        if entry
            .path()
            .join("config")
            .join(format!("{name}.toml"))
            .exists()
        {
            return Err(format!("the role {role} already has a mode named {name}"));
        }
    }
    Ok(())
}

pub fn plugin_names(path: &str) -> Result<Vec<String>, String> {
    let (_, text) = top_file(path)?;
    let value: Value =
        serde_json::from_str(&text).map_err(|e| format!("{path} is not valid JSON: {e}"))?;
    let list = value["plugins"]
        .as_array()
        .ok_or_else(|| format!("{path} has no plugins list"))?;
    Ok(list
        .iter()
        .filter_map(|p| p["name"].as_str().map(str::to_string))
        .collect())
}

pub fn plugin_spans(text: &str) -> Result<(Vec<(usize, usize)>, usize), String> {
    let key = text
        .find("\"plugins\"")
        .ok_or("the marketplace has no plugins")?;
    let open = key + text[key..].find('[').ok_or("plugins is not a list")?;
    let close = json_match(text, open).ok_or("the plugins list has no end")?;
    let mut spans = Vec::new();
    let mut i = open + 1;
    while i < close {
        if text.as_bytes()[i] == b'{' {
            let end = json_match(text, i).ok_or("a plugin has no end")?;
            spans.push((i, end + 1));
            i = end;
        }
        i += 1;
    }
    Ok((spans, close))
}

pub fn json_match(text: &str, open: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let (opener, closer) = if bytes[open] == b'[' {
        (b'[', b']')
    } else {
        (b'{', b'}')
    };
    let (mut depth, mut in_string, mut i) = (0, false, open);
    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if b == b'\\' {
                i += 1;
            } else if b == b'"' {
                in_string = false;
            }
        } else if b == b'"' {
            in_string = true;
        } else if b == opener {
            depth += 1;
        } else if b == closer {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

pub fn source_of(kind: &str, name: &str) -> String {
    format!("./{kind}/{name}")
}

pub fn role_tools_json(body: &str) -> Result<String, String> {
    let value = parse(body)?;
    let lock = stack_lock()?;
    let role = text_of(&value, "role")?;
    check_name(role)?;
    let wanted: Vec<String> = value["tools"]
        .as_array()
        .ok_or("tools is missing")?
        .iter()
        .filter_map(|t| t.as_str().map(str::to_string))
        .collect();
    let (_, text) = top_file(CLAUDE_MARKETPLACE)?;
    let market: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let stack_dir = stack()?;
    let tool_names: Vec<String> = market["plugins"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter(|p| crate::toolplugins::plugin_type(&stack_dir, p) == "tool")
        .filter_map(|p| p["name"].as_str().map(str::to_string))
        .collect();
    if let Some(bad) = wanted.iter().find(|t| !tool_names.contains(t)) {
        return Err(format!("{bad} is not a tool plugin in the marketplace"));
    }
    let path = format!("roles/{role}/config/{role}.toml");
    let full = stack_path(&path)?;
    let text = fs::read_to_string(&full).map_err(|e| format!("cannot read {path}: {e}"))?;
    let (old, span) = inherit_list(&text)?;
    let mut list: Vec<String> = old
        .into_iter()
        .filter(|e| !tool_names.contains(e))
        .collect();
    list.extend(wanted);
    let new_text = match span {
        Some((start, end)) => {
            let one_line = !text[start..end].contains('\n');
            format!(
                "{}{}{}",
                &text[..start],
                toml_array(&list, one_line),
                &text[end..]
            )
        }
        None => {
            let at = first_table(&text);
            let sep = if at > 0 && !text[..at].ends_with('\n') {
                "\n"
            } else {
                ""
            };
            format!(
                "{}{sep}inherit = {}\n{}",
                &text[..at],
                toml_array(&list, true),
                &text[at..]
            )
        }
    };
    save(&full, &path, &new_text)?;
    let deps = crate::repo::whystack_held(&lock, &["deps"]).and_then(|out| {
        let out: Value = serde_json::from_str(&out).map_err(|e| e.to_string())?;
        if out["ok"] == true {
            Ok(())
        } else {
            Err(out["output"]
                .as_str()
                .unwrap_or("whystack deps failed")
                .to_string())
        }
    });
    if let Err(e) = deps {
        return Err(match crate::atomic::write(&full, &text, None) {
            Ok(()) => format!("{e}. The page put {path} back as it was"),
            Err(w) => format!("{e}. The page could not put {path} back: {w}"),
        });
    }
    drop(lock);
    Ok(json!({ "ok": true, "inherit": list }).to_string())
}

pub fn first_table(text: &str) -> usize {
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        if line.trim_start().starts_with('[') {
            return at;
        }
        at += line.len();
    }
    text.len()
}

pub type Inherit = (Vec<String>, Option<(usize, usize)>);
