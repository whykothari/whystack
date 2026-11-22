//! Edits to the stack from the manage view: skill files, role configs, tool MCP servers, hooks, and skills that are off.
//! Each edit writes a stack file only. `whystack link` applies it to this computer.

use crate::setup::{root, stack};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

/// The largest file that the page can save.
pub const MAX_FILE: usize = 512 * 1024;

const STACK_FILE: &str = "agents/stack.toml";
const CLAUDE_MARKETPLACE: &str = ".claude-plugin/marketplace.json";
const CODEX_MARKETPLACE: &str = ".agents/plugins/marketplace.json";
pub const TEXT_TYPES: [&str; 8] = ["md", "toml", "json", "yaml", "yml", "py", "sh", "txt"];

fn parse(body: &str) -> Result<Value, String> {
    serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))
}

fn text_of<'a>(value: &'a Value, key: &str) -> Result<&'a str, String> {
    value[key]
        .as_str()
        .ok_or_else(|| format!("{key} is missing"))
}

/// A name for a new skill, tool, or folder: lowercase letters, digits, and dashes.
fn check_name(name: &str) -> Result<(), String> {
    let ok = !name.is_empty()
        && name.len() <= 64
        && !name.starts_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if ok {
        Ok(())
    } else {
        Err(format!(
            "{name:?} is not a valid name; use lowercase letters, digits, and dashes"
        ))
    }
}

/// A stack path from the page, such as "roles/core/skills/unslop/SKILL.md", as a path on this computer.
/// It must stay in roles/, tools/, or agents/, and no part may be empty, "." or "..".
fn stack_path(path: &str) -> Result<PathBuf, String> {
    let parts: Vec<&str> = path.split('/').collect();
    let safe = |part: &&str| {
        !part.is_empty()
            && *part != "."
            && *part != ".."
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
    };
    if parts.len() < 2
        || !parts.iter().all(safe)
        || !["roles", "tools", "agents"].contains(&parts[0])
    {
        return Err(format!("{path} is not a stack path"));
    }
    Ok(stack()?.join(path))
}

/// Refuses a path when any part of it below the repo root is a link: a folder such as agents/ or a role's skills/,
/// or the file itself. A save or a delete then never goes through a link to a place outside the stack.
/// Parts that do not exist yet are fine, as a new file or folder makes them.
pub fn no_links(full: &Path) -> Result<(), String> {
    let root = root()?;
    let rest = full
        .strip_prefix(&root)
        .map_err(|_| "the path is not in the stack".to_string())?;
    let mut at = root.clone();
    for part in rest.components() {
        at.push(part);
        match fs::symlink_metadata(&at) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(format!(
                    "{} is a link, so the page does not change what is in it",
                    in_repo(&at)
                ));
            }
            Ok(_) => {}
            Err(_) => break,
        }
    }
    Ok(())
}

/// Makes a folder in the stack, and every folder above it, with no link on the way.
fn make_dir(dir: &Path) -> Result<(), String> {
    no_links(dir)?;
    fs::create_dir_all(dir).map_err(|e| format!("cannot make {}: {e}", in_repo(dir)))
}

/// A path as the page shows it: from the repo root, so it holds no user name.
fn in_repo(path: &Path) -> String {
    let root = root().unwrap_or_default();
    path.strip_prefix(&root)
        .unwrap_or(path)
        .display()
        .to_string()
}

/// Writes a new file in the stack, with no link on the way.
fn write_file(file: &Path, text: &str) -> Result<(), String> {
    no_links(file)?;
    fs::write(file, text).map_err(|e| format!("cannot write {}: {e}", in_repo(file)))
}

/// A TOML or JSON file must still parse after the edit.
pub fn check_syntax(path: &str, text: &str) -> Result<(), String> {
    if path.ends_with(".toml") {
        toml::from_str::<toml::Table>(text)
            .map_err(|e| format!("{path} is not valid TOML: {e}"))?;
    } else if path.ends_with(".json") {
        serde_json::from_str::<Value>(text)
            .map_err(|e| format!("{path} is not valid JSON: {e}"))?;
    }
    Ok(())
}

fn save(full: &Path, path: &str, text: &str) -> Result<(), String> {
    check_syntax(path, text)?;
    no_links(full)?;
    crate::atomic::write(full, text, None).map_err(|e| format!("cannot write {path}: {e}"))
}

/// Saves the text of one stack file. A new file goes only into a folder that exists.
pub fn write_json(body: &str) -> Result<String, String> {
    let value = parse(body)?;
    let _lock = stack_lock()?;
    let path = text_of(&value, "path")?;
    let text = text_of(&value, "text")?;
    let full = stack_path(path)?;
    let kind = path.rsplit('.').next().unwrap_or("");
    if !path.contains('.') || !TEXT_TYPES.contains(&kind) {
        return Err(format!(
            "the page edits only text files: {}",
            TEXT_TYPES.join(", ")
        ));
    }
    if !full.parent().is_some_and(Path::is_dir) {
        return Err(format!("the folder of {path} does not exist"));
    }
    save(&full, path, text)?;
    Ok(json!({ "ok": true, "path": path }).to_string())
}

/// "roles/<role>" or "tools/<tool>", as the owner of a skill.
fn owner_dir(owner: &str) -> Result<PathBuf, String> {
    let (kind, name) = owner
        .split_once('/')
        .ok_or("owner is not roles/<role> or tools/<tool>")?;
    if !["roles", "tools"].contains(&kind) {
        return Err("owner is not roles/<role> or tools/<tool>".to_string());
    }
    check_name(name)?;
    let dir = stack()?.join(kind).join(name);
    if dir.is_dir() {
        Ok(dir)
    } else {
        Err(format!("{owner} does not exist"))
    }
}

fn yaml_quote(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Makes a skill folder with a SKILL.md. A call-only skill also gets the Codex file that says so.
pub fn new_skill_json(body: &str) -> Result<String, String> {
    let value = parse(body)?;
    let _lock = stack_lock()?;
    let owner = text_of(&value, "owner")?;
    let name = text_of(&value, "name")?;
    let description = text_of(&value, "description")?.trim();
    let call_only = value["call_only"].as_bool().unwrap_or(true);
    check_name(name)?;
    if description.is_empty() || description.contains('\n') {
        return Err("give a description of one line".to_string());
    }
    let skills = owner_dir(owner)?.join("skills");
    let folder = skills.join(name);
    if folder.exists() {
        return Err(format!("{owner} already has a skill named {name}"));
    }
    let invoke = if call_only {
        "disable-model-invocation: true\n"
    } else {
        ""
    };
    let text = format!(
        "---\nname: {name}\ndescription: {}\n{invoke}---\n\n# {name}\n\nWrite the steps of the skill here.\n",
        yaml_quote(description)
    );
    make_dir(&folder)?;
    write_file(&folder.join("SKILL.md"), &text)?;
    if call_only {
        make_dir(&folder.join("agents"))?;
        write_file(
            &folder.join("agents/openai.yaml"),
            "policy:\n  allow_implicit_invocation: false\n",
        )?;
    }
    Ok(json!({ "ok": true, "path": format!("{owner}/skills/{name}/SKILL.md") }).to_string())
}

/// Whether git has a committed copy of a skill folder, so the page can say what a delete loses.
/// A stack with no git, such as the default whystack home, has none.
pub fn skill_copy_json(owner: &str, name: &str) -> Result<String, String> {
    check_name(name)?;
    let folder = owner_dir(owner)?.join("skills").join(name);
    let rel = folder
        .strip_prefix(root()?)
        .map_err(|_| "the skill is not in the stack".to_string())?
        .to_string_lossy()
        .into_owned();
    let committed = crate::repo::is_git()
        && crate::repo::git(&["ls-tree", "--name-only", "HEAD", "--", &rel])
            .is_ok_and(|out| !crate::repo::lines(&out).is_empty());
    Ok(json!({ "committed": committed }).to_string())
}

/// Deletes one skill folder, with all its files. git keeps the last committed copy, if there is one.
pub fn delete_skill_json(body: &str) -> Result<String, String> {
    let value = parse(body)?;
    let _lock = stack_lock()?;
    let owner = text_of(&value, "owner")?;
    let name = text_of(&value, "name")?;
    check_name(name)?;
    let folder = owner_dir(owner)?.join("skills").join(name);
    no_links(&folder)?;
    if !folder.join("SKILL.md").is_file() {
        return Err(format!("{owner} has no skill named {name}"));
    }
    fs::remove_dir_all(&folder).map_err(|e| format!("cannot delete {name}: {e}"))?;
    Ok(json!({ "ok": true }).to_string())
}

// --- stack.toml -------------------------------------------------------------

/// The name of a table header line, such as "claude.skills" for "[claude.skills]" or "[[claude.skills]]".
fn header(line: &str) -> Option<&str> {
    let line = line.trim();
    let inner = line
        .strip_prefix("[[")
        .and_then(|l| l.split("]]").next())
        .or_else(|| line.strip_prefix('[').and_then(|l| l.split(']').next()))?;
    Some(inner.trim())
}

/// The byte range of a table's lines after its header, up to the next header.
fn table_body(text: &str, table: &str) -> Option<(usize, usize)> {
    let mut at = 0;
    let mut start = None;
    for line in text.split_inclusive('\n') {
        let end = at + line.len();
        if let Some(name) = header(line) {
            if start.is_some() {
                return start.map(|s| (s, at));
            }
            if name == table && !line.trim_start().starts_with("[[") {
                start = Some(end);
            }
        }
        at = end;
    }
    start.map(|s| (s, text.len()))
}

/// A TOML list. A list that was on one line stays on one line, so an edit back and forth leaves the file as it was.
fn toml_array(items: &[String], one_line: bool) -> String {
    if items.is_empty() {
        return "[]".to_string();
    }
    if one_line {
        let quoted: Vec<String> = items
            .iter()
            .map(|item| Value::String(item.clone()).to_string())
            .collect();
        return format!("[{}]", quoted.join(", "));
    }
    let lines: String = items
        .iter()
        .map(|item| format!("  {},\n", Value::String(item.clone())))
        .collect();
    format!("[\n{lines}]")
}

/// Sets `off` in one skills table of stack.toml, and keeps every other line and comment as it is.
fn set_off(text: &str, table: &str, off: &[String]) -> Result<String, String> {
    let new_line = |one_line| format!("off = {}", toml_array(off, one_line));
    let Some((start, end)) = table_body(text, table) else {
        // A table that does not exist goes at the end.
        let sep = if text.ends_with('\n') { "" } else { "\n" };
        return Ok(format!("{text}{sep}\n[{table}]\n{}\n", new_line(false)));
    };
    let body = &text[start..end];
    let key = body
        .match_indices("off")
        .find(|(i, _)| {
            let line_start = body[..*i].rfind('\n').map_or(0, |n| n + 1);
            body[line_start..*i].trim().is_empty() && body[i + 3..].trim_start().starts_with('=')
        })
        .map(|(i, _)| i);
    let new_body = match key {
        Some(i) => {
            let rest = &body[i..];
            let open = rest.find('[').ok_or("off is not a list")?;
            let close = matching(rest, open).ok_or("the off list has no end")?;
            let one_line = !rest[open..close].contains('\n');
            format!("{}{}{}", &body[..i], new_line(one_line), &rest[close + 1..])
        }
        None => format!("{}\n{body}", new_line(false)),
    };
    Ok(format!("{}{new_body}{}", &text[..start], &text[end..]))
}

/// The index of the bracket that closes the one at `open`, outside strings and comments.
fn matching(text: &str, open: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let (opener, closer) = match bytes[open] {
        b'[' => (b'[', b']'),
        b'{' => (b'{', b'}'),
        _ => return None,
    };
    let mut depth = 0;
    let mut quote: Option<u8> = None;
    let mut comment = false;
    let mut i = open;
    while i < bytes.len() {
        let b = bytes[i];
        if comment {
            comment = b != b'\n';
        } else if let Some(q) = quote {
            if b == b'\\' && q == b'"' {
                i += 1;
            } else if b == q {
                quote = None;
            }
        } else if b == b'"' || b == b'\'' {
            quote = Some(b);
        } else if b == b'#' && opener == b'[' {
            comment = true;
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

fn stack_file() -> Result<(PathBuf, String), String> {
    let full = stack()?.join(STACK_FILE);
    // A linked folder on the way, such as agents -> elsewhere, can lead out of the stack, so the page reads and
    // writes the file only as a plain file in the stack.
    if !crate::repo::is_plain_file(&stack()?, &full) {
        return Err(format!(
            "{STACK_FILE} is not a plain file in the stack, so the page does not read it"
        ));
    }
    let text = fs::read_to_string(&full).map_err(|e| format!("cannot read {STACK_FILE}: {e}"))?;
    Ok((full, text))
}

/// Turns one skill off or on in [skills], [claude.skills], or [codex.skills].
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

/// The byte range of every table whose name starts with `prefix`, when they stand together.
fn block(text: &str, prefix: &str) -> Result<Option<(usize, usize)>, String> {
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

const BLOCKS: [&str; 2] = ["claude.hooks", "codex.hooks"];

/// The TOML text of the hook tables of each harness.
pub fn hooks_json() -> Result<String, String> {
    let (_, text) = stack_file()?;
    let mut out = serde_json::Map::new();
    for prefix in BLOCKS {
        let part = block(&text, prefix)?.map_or("", |(s, e)| &text[s..e]);
        out.insert(prefix.to_string(), json!(part.trim_end()));
    }
    Ok(Value::Object(out).to_string())
}

/// Replaces the hook tables of one harness. Each table in the new text must belong to that harness.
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
            // New hook tables go before the next harness, or at the end.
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
    // The new tables come with LF line ends. A CRLF file keeps CRLF on every line, so its line ends do not mix.
    let new_text = if text.contains("\r\n") {
        new_text.replace("\r\n", "\n").replace('\n', "\r\n")
    } else {
        new_text
    };
    save(&full, STACK_FILE, &new_text)?;
    Ok(json!({ "ok": true }).to_string())
}

// --- Marketplaces -----------------------------------------------------------

fn top_file(path: &str) -> Result<(PathBuf, String), String> {
    let full = root()?.join(path);
    let text = fs::read_to_string(&full).map_err(|e| format!("cannot read {path}: {e}"))?;
    Ok((full, text))
}

/// Words that whystack mode reads as a command, not as the name of a mode.
const RESERVED_MODES: [&str; 1] = ["none"];

/// A role and a tool are plugins with one name space, so a new one needs a name that is free in both
/// marketplaces before any file is made.
fn plugin_name_free(name: &str) -> Result<(), String> {
    for path in [CLAUDE_MARKETPLACE, CODEX_MARKETPLACE] {
        if plugin_names(path)?.iter().any(|n| n == name) {
            return Err(format!("{path} already has a plugin named {name}"));
        }
    }
    Ok(())
}

/// A mode is a role or a profile, and whystack mode finds it by name in every role. A new one needs a name
/// that no role and no profile of any role has.
fn mode_name_free(name: &str) -> Result<(), String> {
    // whystack mode none removes the mode of a project, so no mode can have that name.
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

/// The name of each plugin in a marketplace, roles and tools alike.
fn plugin_names(path: &str) -> Result<Vec<String>, String> {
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

/// The byte range of each object in the "plugins" list of a marketplace.
fn plugin_spans(text: &str) -> Result<(Vec<(usize, usize)>, usize), String> {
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

/// Like `matching`, for JSON: no comments, and only double quotes.
fn json_match(text: &str, open: usize) -> Option<usize> {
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

fn plugin_source(plugin: &Value) -> &str {
    plugin["source"]
        .as_str()
        .or_else(|| plugin["source"]["path"].as_str())
        .unwrap_or("")
}

fn source_of(kind: &str, name: &str) -> Result<String, String> {
    let prefix = crate::setup::stack_prefix(&root()?);
    Ok(format!("./{prefix}{kind}/{name}"))
}

/// Sets the tools in `inherit` in the config of a role, and keeps its other entries, such as a role it inherits.
/// whystack deps then writes the marketplace dependencies from it, so the page and the command agree.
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
    let tool_names: Vec<String> = market["plugins"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter(|p| plugin_source(p).contains("tools/"))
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
            // A config with no inherit key gets one above its first table, also when the file starts with one.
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
    // whystack deps runs under the same lock, so nothing else writes the stack in between. When it fails, the
    // config gets its old text back, byte for byte, and the page gets the error.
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

/// The byte offset of the first table header line, such as [claude], or the end of the text. A top-level key
/// must go before it, or TOML reads it as a key of that table.
fn first_table(text: &str) -> usize {
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        if line.trim_start().starts_with('[') {
            return at;
        }
        at += line.len();
    }
    text.len()
}

/// The names in the top-level `inherit = [...]` of a config, and the byte range of its list.
type Inherit = (Vec<String>, Option<(usize, usize)>);

fn inherit_list(text: &str) -> Result<Inherit, String> {
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if trimmed.starts_with('[') {
            break;
        }
        if let Some(rest) = trimmed.strip_prefix("inherit")
            && rest.trim_start().starts_with('=')
        {
            let open = at + line.find('[').ok_or("inherit is not a list")?;
            let close = matching(text, open).ok_or("the inherit list has no end")?;
            let inner = &text[open + 1..close];
            // A list of names in double quotes reads as JSON once comments and a last comma go.
            let clean: Vec<&str> = inner
                .lines()
                .map(|l| l.split('#').next().unwrap_or(""))
                .collect();
            let joined = clean.join("\n");
            let joined = joined.trim().trim_end_matches(',');
            let items: Vec<String> = serde_json::from_str(&format!("[{joined}]"))
                .map_err(|_| "inherit must be a list of names in double quotes".to_string())?;
            return Ok((items, Some((open, close + 1))));
        }
        at += line.len();
    }
    Ok((Vec::new(), None))
}

fn append_plugin(path: &str, entry: &str) -> Result<(), String> {
    let (full, text) = top_file(path)?;
    let (spans, close) = plugin_spans(&text)?;
    let new_text = match spans.last() {
        Some(&(_, end)) => format!("{},\n{entry}{}", &text[..end], &text[end..]),
        None => format!(
            "{}\n{entry}\n  {}",
            text[..close].trim_end(),
            &text[close..]
        ),
    };
    save(&full, path, &new_text)
}

/// Makes a tool folder with a plugin manifest, an empty MCP file, and one skill, and adds it to both marketplaces.
pub fn new_tool_json(body: &str) -> Result<String, String> {
    let value = parse(body)?;
    let _lock = stack_lock()?;
    let name = text_of(&value, "name")?;
    let description = text_of(&value, "description")?.trim();
    check_name(name)?;
    if description.is_empty() || description.contains('\n') {
        return Err("give a description of one line".to_string());
    }
    let dir = stack()?.join("tools").join(name);
    if dir.exists() {
        return Err(format!("a tool named {name} already exists"));
    }
    // whystack mode reads a tool name as a mode too, so it must not be a role or a profile.
    mode_name_free(name)?;
    plugin_name_free(name)?;
    let source = source_of("tools", name)?;
    let desc = Value::String(description.to_string());
    let plugin = json!({ "name": name, "description": description, "version": "0.1.0" });
    let mcp = json!({ "$schema": "https://agent-plugins.org/schemas/1.0.0/mcp.schema.json", "mcpServers": {} });
    let pretty = |v: &Value| serde_json::to_string_pretty(v).unwrap_or_default() + "\n";
    let claude = format!(
        "    {{\n      \"name\": {},\n      \"source\": {},\n      \"description\": {desc},\n      \"strict\": false,\n      \"mcpServers\": \"./mcp.json\"\n    }}",
        Value::String(name.to_string()),
        Value::String(source.clone())
    );
    let codex = format!(
        "    {{\n      \"name\": {},\n      \"source\": {{\n        \"source\": \"local\",\n        \"path\": {}\n      }},\n      \"policy\": {{\n        \"installation\": \"AVAILABLE\",\n        \"authentication\": \"ON_INSTALL\"\n      }},\n      \"category\": \"Productivity\"\n    }}",
        Value::String(name.to_string()),
        Value::String(source)
    );
    all_or_nothing(&dir, name, || {
        write_new(&dir.join("plugin.json"), &pretty(&plugin))?;
        write_new(&dir.join("mcp.json"), &pretty(&mcp))?;
        write_new(
            &dir.join("skills").join(name).join("SKILL.md"),
            &format!(
                "---\nname: {name}\ndescription: {}\ndisable-model-invocation: true\n---\n\n# {name}\n\nSay how agents use {name}.\n",
                yaml_quote(description)
            ),
        )?;
        // A tool skill loads only when called, like every skill that is not a role skill.
        write_new(
            &dir.join("skills").join(name).join("agents/openai.yaml"),
            "policy:\n  allow_implicit_invocation: false\n",
        )?;
        append_plugin(CLAUDE_MARKETPLACE, &claude)?;
        append_plugin(CODEX_MARKETPLACE, &codex)
    })?;
    Ok(json!({ "ok": true, "path": format!("tools/{name}") }).to_string())
}

/// The one lock of every writer of the stack: each edit here, and each whystack command, such as whystack deps,
/// which writes the marketplaces. A new role, tool, or profile holds it for the whole request: the name checks,
/// the folder, and both marketplaces.
fn stack_lock() -> Result<crate::repo::RunLock, String> {
    crate::repo::one_at_a_time()
}

/// Makes a new folder and adds the plugin `name` to both marketplaces, all or nothing. On any error the folder
/// goes, and each marketplace loses only the entry of `name` that this request added, read again from the file
/// as it is now, so an edit made meanwhile stays. The same request can then run again.
fn all_or_nothing(
    dir: &Path,
    name: &str,
    make: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    let had: Vec<bool> = [CLAUDE_MARKETPLACE, CODEX_MARKETPLACE]
        .into_iter()
        .map(|path| plugin_names(path).map(|n| n.iter().any(|n| n == name)))
        .collect::<Result<_, _>>()?;
    let result = make();
    if result.is_err() {
        if dir.is_dir() && no_links(dir).is_ok() {
            let _ = fs::remove_dir_all(dir);
        }
        for (path, had) in [CLAUDE_MARKETPLACE, CODEX_MARKETPLACE].into_iter().zip(had) {
            if !had {
                let _ = remove_plugin(path, name);
            }
        }
    }
    result
}

/// Takes the entry of the plugin `name` out of a marketplace, with the comma before or after it.
fn remove_plugin(path: &str, name: &str) -> Result<(), String> {
    let (full, text) = top_file(path)?;
    match without_plugin(&text, name)? {
        Some(new_text) => save(&full, path, &new_text),
        None => Ok(()),
    }
}

/// The marketplace text with the entry of `name` taken out, or None when it has no such entry.
fn without_plugin(text: &str, name: &str) -> Result<Option<String>, String> {
    let (spans, _) = plugin_spans(text)?;
    let named = |&(start, end): &(usize, usize)| {
        serde_json::from_str::<Value>(&text[start..end]).is_ok_and(|v| v["name"] == name)
    };
    let Some(i) = spans.iter().position(named) else {
        return Ok(None);
    };
    let (start, end) = spans[i];
    let new_text = if i > 0 {
        format!("{}{}", &text[..spans[i - 1].1], &text[end..])
    } else if let Some(&(next, _)) = spans.get(1) {
        format!("{}{}", &text[..start], &text[next..])
    } else {
        format!("{}{}", text[..start].trim_end(), &text[end..])
    };
    Ok(Some(new_text))
}

fn write_new(file: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = file.parent() {
        make_dir(parent)?;
    }
    write_file(file, text)
}

fn mode_config(name: &str) -> String {
    format!(
        "# The {name} mode. whystack mode {name} applies it to a project.\n\
         # A profile in config/<profile>.toml overrides this file. Lists replace, except inherit, which adds up.\n\
         \n\
         # The plugins that this mode turns on with the role: tools, and other roles or sub-roles.\n\
         # whystack writes them as the dependencies of the role in .claude-plugin/marketplace.json.\n\
         inherit = []\n\
         \n\
         # mcp = []     # the core MCP servers of this mode, by name. No list: every one. The role and its tools bring their own.\n\
         # plugins = [] # outside plugins that this mode turns on, such as \"name@marketplace\".\n\
         \n\
         # [network]\n\
         # allow = []   # domains that agent shell commands can reach\n"
    )
}

fn profile_config(role: &str, name: &str) -> String {
    format!(
        "# The {name} profile of the {role} mode. whystack mode {name} applies it to a project.\n\
         # It overrides config/{role}.toml, and lists replace.\n\
         \n\
         # mcp = []     # a part of the MCP servers that the {role} mode has, by name\n\
         # plugins = [] # a part of the plugins in config/{role}.toml\n"
    )
}

/// Makes a role: a mode with its own skill, config, plugin manifest, and MCP file, in both marketplaces.
pub fn new_role_json(body: &str) -> Result<String, String> {
    let value = parse(body)?;
    let _lock = stack_lock()?;
    let name = text_of(&value, "name")?;
    let description = text_of(&value, "description")?.trim();
    check_name(name)?;
    if description.is_empty() || description.contains('\n') {
        return Err("give a description of one line".to_string());
    }
    let dir = stack()?.join("roles").join(name);
    if dir.exists() {
        return Err(format!("a role named {name} already exists"));
    }
    mode_name_free(name)?;
    plugin_name_free(name)?;
    let source = source_of("roles", name)?;
    let pretty = |v: &Value| serde_json::to_string_pretty(v).unwrap_or_default() + "\n";
    let plugin = json!({
        "$schema": "https://agent-plugins.org/schemas/1.0.0/plugin.schema.json",
        "name": name, "version": "0.1.0", "description": description,
    });
    let mcp = json!({ "$schema": "https://agent-plugins.org/schemas/1.0.0/mcp.schema.json", "mcpServers": {} });
    all_or_nothing(&dir, name, || {
        write_new(&dir.join("plugin.json"), &pretty(&plugin))?;
        write_new(&dir.join("mcp.json"), &pretty(&mcp))?;
        write_new(
            &dir.join("config").join(format!("{name}.toml")),
            &mode_config(name),
        )?;
        write_new(
            &dir.join("skills").join(name).join("SKILL.md"),
            &format!(
                "---\nname: {name}\ndescription: {}\n---\n\n# {name}\n\nWrite the shared rules of this mode here. Name its profiles, and when to use each one.\n",
                yaml_quote(description)
            ),
        )?;
        let quote = |t: &str| Value::String(t.to_string());
        let claude = format!(
            "    {{\n      \"name\": {},\n      \"source\": {},\n      \"description\": {},\n      \"strict\": false,\n      \"mcpServers\": \"./mcp.json\"\n    }}",
            quote(name),
            quote(&source),
            quote(description)
        );
        let codex = format!(
            "    {{\n      \"name\": {},\n      \"source\": {{\n        \"source\": \"local\",\n        \"path\": {}\n      }},\n      \"policy\": {{\n        \"installation\": \"AVAILABLE\",\n        \"authentication\": \"ON_INSTALL\"\n      }},\n      \"category\": \"Productivity\"\n    }}",
            quote(name),
            quote(&source)
        );
        append_plugin(CLAUDE_MARKETPLACE, &claude)?;
        append_plugin(CODEX_MARKETPLACE, &codex)
    })?;
    Ok(json!({ "ok": true, "path": format!("roles/{name}") }).to_string())
}

/// Makes a profile in a role: config/<name>.toml and a skill of the same name that loads only when called.
pub fn new_profile_json(body: &str) -> Result<String, String> {
    let value = parse(body)?;
    let _lock = stack_lock()?;
    let role = text_of(&value, "role")?;
    let name = text_of(&value, "name")?;
    let description = text_of(&value, "description")?.trim();
    check_name(role)?;
    check_name(name)?;
    if role == "core" {
        return Err("core is the base of every mode, so it has no profiles".to_string());
    }
    if description.is_empty() || description.contains('\n') {
        return Err("give a description of one line".to_string());
    }
    let dir = owner_dir(&format!("roles/{role}"))?;
    let config = dir.join("config").join(format!("{name}.toml"));
    if config.exists() {
        return Err(format!("{role} already has a profile named {name}"));
    }
    // whystack mode finds a mode by its name in every role, so the name must be free in all of them, and
    // free of every plugin name too, as the CLI reads a plugin name as a mode.
    mode_name_free(name)?;
    plugin_name_free(name)?;
    let skill = dir.join("skills").join(name);
    if !skill.join("SKILL.md").is_file() {
        write_new(
            &skill.join("SKILL.md"),
            &format!(
                "---\nname: {name}\ndescription: {}\ndisable-model-invocation: true\n---\n\n# {name}\n\nWrite what this profile does that the {role} mode does not.\n",
                yaml_quote(description)
            ),
        )?;
        write_new(
            &skill.join("agents/openai.yaml"),
            "policy:\n  allow_implicit_invocation: false\n",
        )?;
    }
    write_new(&config, &profile_config(role, name))?;
    Ok(json!({ "ok": true, "path": format!("roles/{role}/config/{name}.toml") }).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_only_its_own_plugin_entry() {
        let text = "{\n  \"plugins\": [\n    {\"name\": \"a\"},\n    {\"name\": \"b\"},\n    {\"name\": \"c\"}\n  ]\n}\n";
        let parse = |t: &str| serde_json::from_str::<Value>(t).unwrap()["plugins"].clone();
        for (gone, left) in [("a", ["b", "c"]), ("b", ["a", "c"]), ("c", ["a", "b"])] {
            let out = without_plugin(text, gone).unwrap().unwrap();
            assert_eq!(
                parse(&out),
                json!(left.map(|n| json!({ "name": n }))),
                "{gone}"
            );
        }
        assert_eq!(without_plugin(text, "z").unwrap(), None);
        let one = "{\n  \"plugins\": [\n    {\"name\": \"a\"}\n  ]\n}\n";
        assert_eq!(
            parse(&without_plugin(one, "a").unwrap().unwrap()),
            json!([])
        );
    }

    #[test]
    fn refuses_the_name_none_for_a_mode() {
        assert!(mode_name_free("none").is_err());
    }

    #[test]
    fn checks_paths_and_names() {
        assert!(check_name("pen-design").is_ok());
        assert!(check_name("Pen").is_err());
        assert!(check_name("../x").is_err());
        for bad in [
            "../x/SKILL.md",
            "roles/../../x",
            "app/bin/whystack",
            "roles",
            "roles//x",
            "/roles/x",
        ] {
            assert!(stack_path(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn puts_top_level_keys_before_the_first_table() {
        assert_eq!(first_table("[claude]\nx = 1\n"), 0);
        assert_eq!(first_table("# a\nmcp = []\n  [codex]\n"), 13);
        assert_eq!(first_table("a = 1\n"), 6);
    }

    #[test]
    fn sets_off_and_keeps_comments() {
        let text = "[skills]\n# keep me\noff = [\n  \"a\", # why\n  \"b\",\n]\n\n[claude]\nx = 1\n";
        let out = set_off(text, "skills", &["a".into(), "c".into()]).unwrap();
        assert_eq!(
            out,
            "[skills]\n# keep me\noff = [\n  \"a\",\n  \"c\",\n]\n\n[claude]\nx = 1\n"
        );
        let out = set_off(
            "[claude.skills]\noff = []\n",
            "claude.skills",
            &["z".into()],
        )
        .unwrap();
        assert_eq!(out, "[claude.skills]\noff = [\"z\"]\n");
        let out = set_off("[ui]\n", "codex.skills", &[]).unwrap();
        assert_eq!(out, "[ui]\n\n[codex.skills]\noff = []\n");
        // A one-line list stays on one line, so off and on again gives the same file.
        let text = "[codex.skills]\noff = [\"g\"]\n";
        let on = set_off(text, "codex.skills", &["g".into(), "h".into()]).unwrap();
        assert_eq!(on, "[codex.skills]\noff = [\"g\", \"h\"]\n");
        assert_eq!(set_off(&on, "codex.skills", &["g".into()]).unwrap(), text);
    }

    #[test]
    fn finds_the_hook_block() {
        let text = "[claude]\na = 1\n\n[[claude.hooks.PreToolUse]]\nm = \"x\"\n\n[[claude.hooks.PreToolUse.hooks]]\nc = \"y\"\n\n[codex]\n";
        let (s, e) = block(text, "claude.hooks").unwrap().unwrap();
        assert!(text[s..e].starts_with("[[claude.hooks.PreToolUse]]"));
        assert!(text[e..].starts_with("[codex]"));
        assert!(block(text, "codex.hooks").unwrap().is_none());
    }
}
