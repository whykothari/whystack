use crate::setup::{root, stack};
use crate::shelf::SKILLS;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

pub const MAX_FILE: usize = 512 * 1024;

const STACK_FILE: &str = "agents/stack.toml";
const MCP: &str = "mcp-registry";
pub(crate) const CLAUDE_MARKETPLACE: &str = ".claude-plugin/marketplace.json";
pub(crate) const CODEX_MARKETPLACE: &str = ".agents/plugins/marketplace.json";
pub const TEXT_TYPES: [&str; 8] = ["md", "toml", "json", "yaml", "yml", "py", "sh", "txt"];

pub(crate) fn parse(body: &str) -> Result<Value, String> {
    serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))
}

pub(crate) fn text_of<'a>(value: &'a Value, key: &str) -> Result<&'a str, String> {
    value[key]
        .as_str()
        .ok_or_else(|| format!("{key} is missing"))
}

pub(crate) fn check_name(name: &str) -> Result<(), String> {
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

fn stack_path(path: &str) -> Result<PathBuf, String> {
    let stack = stack()?;
    let path = &crate::shelf::real_path(&stack, path);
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
        || !["roles", "tools", "agents", SKILLS, MCP].contains(&parts[0])
    {
        return Err(format!("{path} is not a stack path"));
    }
    Ok(stack.join(path))
}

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

pub(crate) fn make_dir(dir: &Path) -> Result<(), String> {
    no_links(dir)?;
    fs::create_dir_all(dir).map_err(|e| format!("cannot make {}: {e}", in_repo(dir)))
}

fn in_repo(path: &Path) -> String {
    let root = root().unwrap_or_default();
    path.strip_prefix(&root)
        .unwrap_or(path)
        .display()
        .to_string()
}

fn write_file(file: &Path, text: &str) -> Result<(), String> {
    no_links(file)?;
    fs::write(file, text).map_err(|e| format!("cannot write {}: {e}", in_repo(file)))
}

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

pub(crate) fn save(full: &Path, path: &str, text: &str) -> Result<(), String> {
    check_syntax(path, text)?;
    no_links(full)?;
    crate::atomic::write(full, text, None).map_err(|e| format!("cannot write {path}: {e}"))
}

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

pub(crate) fn owner_dir(owner: &str) -> Result<PathBuf, String> {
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

pub(crate) fn skill_folder(owner: &str, name: &str) -> Result<PathBuf, String> {
    let stack = stack()?;
    if owner == SKILLS {
        return if crate::shelf::on(&stack) {
            Ok(stack.join(SKILLS).join(name))
        } else {
            Err(format!("the stack has no {SKILLS}/"))
        };
    }
    let dir = owner_dir(owner)?;
    if owner.starts_with("roles/") && crate::shelf::on(&stack) {
        Ok(stack.join(SKILLS).join(name))
    } else {
        Ok(dir.join("skills").join(name))
    }
}

pub(crate) fn mode_path(role: &str, mode: &str) -> String {
    format!("roles/{role}/{mode}/{mode}.toml")
}

pub(crate) fn own_config(owner: &str) -> Option<(String, PathBuf)> {
    let role = owner.strip_prefix("roles/")?;
    let stack = stack().ok()?;
    crate::shelf::on(&stack).then(|| {
        let path = mode_path(role, role);
        (path.clone(), stack.join(path))
    })
}

pub(crate) fn yaml_quote(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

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
    let folder = skill_folder(owner, name)?;
    let config = own_config(owner);
    if folder.exists() {
        let holder = if config.is_some() {
            format!("{SKILLS}/")
        } else {
            owner.to_string()
        };
        return Err(format!("{holder} already has a skill named {name}"));
    }
    if let Some((path, full)) = &config
        && !full.is_file()
    {
        return Err(format!("{path} does not exist"));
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
    let path = match config {
        Some((path, full)) => {
            add_to_list(&full, &path, "skills", name)?;
            format!("{SKILLS}/{name}/SKILL.md")
        }
        None => format!("{owner}/skills/{name}/SKILL.md"),
    };
    Ok(json!({ "ok": true, "path": path }).to_string())
}

pub fn skill_copy_json(owner: &str, name: &str) -> Result<String, String> {
    check_name(name)?;
    let folder = skill_folder(owner, name)?;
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

pub fn delete_skill_json(body: &str) -> Result<String, String> {
    let value = parse(body)?;
    let _lock = stack_lock()?;
    let owner = text_of(&value, "owner")?;
    let name = text_of(&value, "name")?;
    check_name(name)?;
    let folder = skill_folder(owner, name)?;
    no_links(&folder)?;
    if !folder.join("SKILL.md").is_file() {
        return Err(format!("{owner} has no skill named {name}"));
    }
    let stack = stack()?;
    if crate::shelf::on(&stack) && (owner == SKILLS || owner.starts_with("roles/")) {
        let roles: Vec<String> = fs::read_dir(stack.join("roles"))
            .map_err(|e| e.to_string())?
            .flatten()
            .map(|r| r.file_name().to_string_lossy().into_owned())
            .collect();
        for role in &roles {
            if owner != SKILLS && owner != format!("roles/{role}") {
                continue;
            }
            for full in crate::shelf::config_files(&stack, role) {
                remove_from_list(&full, &in_repo(&full), "skills", name)?;
                let copy = full.with_file_name("skills").join(name);
                if copy.is_dir() {
                    fs::remove_dir_all(&copy)
                        .map_err(|e| format!("cannot delete {}: {e}", in_repo(&copy)))?;
                }
            }
        }
        let used = roles
            .iter()
            .any(|r| crate::shelf::listed(&stack, r).iter().any(|n| n == name));
        if used {
            return Ok(json!({ "ok": true }).to_string());
        }
    }
    crate::trash::put_skill(&folder, owner, name)?;
    Ok(json!({ "ok": true }).to_string())
}

fn header(line: &str) -> Option<&str> {
    let line = line.trim();
    let inner = line
        .strip_prefix("[[")
        .and_then(|l| l.split("]]").next())
        .or_else(|| line.strip_prefix('[').and_then(|l| l.split(']').next()))?;
    Some(inner.trim())
}

pub(crate) fn toml_array(items: &[String], one_line: bool) -> String {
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
    if !crate::repo::is_plain_file(&stack()?, &full) {
        return Err(format!(
            "{STACK_FILE} is not a plain file in the stack, so the page does not read it"
        ));
    }
    let text = fs::read_to_string(&full).map_err(|e| format!("cannot read {STACK_FILE}: {e}"))?;
    Ok((full, text))
}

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

pub(crate) fn top_file(path: &str) -> Result<(PathBuf, String), String> {
    let full = root()?.join(path);
    let text = fs::read_to_string(&full).map_err(|e| format!("cannot read {path}: {e}"))?;
    Ok((full, text))
}

const RESERVED_MODES: [&str; 1] = ["none"];

pub(crate) fn plugin_name_free(name: &str) -> Result<(), String> {
    for path in [CLAUDE_MARKETPLACE, CODEX_MARKETPLACE] {
        if plugin_names(path)?.iter().any(|n| n == name) {
            return Err(format!("{path} already has a plugin named {name}"));
        }
    }
    Ok(())
}

pub(crate) fn mode_name_free(name: &str) -> Result<(), String> {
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
        if entry.path().join(name).exists() {
            return Err(format!("the role {role} already has a mode named {name}"));
        }
    }
    Ok(())
}

pub(crate) fn plugin_names(path: &str) -> Result<Vec<String>, String> {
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

pub(crate) fn source_of(kind: &str, name: &str) -> String {
    format!("./{kind}/{name}")
}

pub(crate) fn tool_plugins() -> Result<Vec<String>, String> {
    let (_, text) = top_file(CLAUDE_MARKETPLACE)?;
    let market: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let stack_dir = stack()?;
    Ok(market["plugins"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter(|p| crate::toolplugins::plugin_type(&stack_dir, p) == "tool")
        .filter_map(|p| p["name"].as_str().map(str::to_string))
        .collect())
}

type Change = (PathBuf, String, String, String);

fn targets<'a>(
    value: &'a Value,
    role: &str,
    key: &str,
) -> Result<Vec<(String, &'a Value)>, String> {
    let mode = value["mode"].as_str().unwrap_or(role);
    check_name(mode)?;
    let mut out = vec![(mode.to_string(), &value[key])];
    for item in value["also"].as_array().into_iter().flatten() {
        let other = text_of(item, "mode")?;
        check_name(other)?;
        if !out.iter().any(|(n, _)| n == other) {
            out.push((other.to_string(), &item[key]));
        }
    }
    Ok(out)
}

fn change(
    role: &str,
    mode: &str,
    edit: impl FnOnce(&str) -> Result<String, String>,
) -> Result<Change, String> {
    let path = mode_path(role, mode);
    let full = stack_path(&path)?;
    let text = fs::read_to_string(&full).map_err(|e| format!("cannot read {path}: {e}"))?;
    let new = edit(&text)?;
    Ok((full, path, text, new))
}

fn put_back(changes: &[Change], error: String) -> String {
    let failed: Vec<&str> = changes
        .iter()
        .filter(|(full, _, old, _)| crate::atomic::write(full, old, None).is_err())
        .map(|(_, path, _, _)| path.as_str())
        .collect();
    if failed.is_empty() {
        format!("{error}. The page put each file back as it was")
    } else {
        format!("{error}. The page could not put back {}", failed.join(", "))
    }
}

fn save_all(changes: &[Change]) -> Result<(), String> {
    for (at, (full, path, _, new)) in changes.iter().enumerate() {
        if let Err(e) = save(full, path, new) {
            return Err(put_back(&changes[..at], e));
        }
    }
    Ok(())
}

pub fn role_tools_json(body: &str) -> Result<String, String> {
    let value = parse(body)?;
    let lock = stack_lock()?;
    let role = text_of(&value, "role")?;
    check_name(role)?;
    let tool_names = tool_plugins()?;
    let mut changes = Vec::new();
    let mut lists = Vec::new();
    for (mode, tools) in targets(&value, role, "tools")? {
        let wanted: Vec<String> = tools
            .as_array()
            .ok_or("tools is missing")?
            .iter()
            .filter_map(|t| t.as_str().map(str::to_string))
            .collect();
        if let Some(bad) = wanted.iter().find(|t| !tool_names.contains(t)) {
            return Err(format!("{bad} is not a tool plugin in the marketplace"));
        }
        changes.push(change(role, &mode, |text| {
            let (old, _) = key_list(text, "inherit")?;
            let mut list: Vec<String> = old
                .into_iter()
                .filter(|e| !tool_names.contains(e))
                .collect();
            list.extend(wanted.iter().cloned());
            lists.push(list.clone());
            with_list(text, "inherit", &list)
        })?);
    }
    save_all(&changes)?;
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
        return Err(put_back(&changes, e));
    }
    drop(lock);
    Ok(json!({ "ok": true, "inherit": lists[0] }).to_string())
}

fn listed_names(stack: &Path, key: &str, value: &Value) -> Result<Vec<String>, String> {
    let mut list: Vec<String> = Vec::new();
    for item in value.as_array().ok_or("names is missing")? {
        let name = item.as_str().ok_or("names must be a list of names")?;
        if key == "plugins" {
            if !crate::newmode::plugin_id(name) {
                return Err(format!("{name} is not a plugin id; use name@marketplace"));
            }
            if !list.iter().any(|n| n == name) {
                list.push(name.to_string());
            }
            continue;
        }
        check_name(name)?;
        let (shelf, found) = match key {
            "skills" => (SKILLS, stack.join(SKILLS).join(name).join("SKILL.md")),
            "mcp" => (MCP, stack.join(MCP).join(format!("{name}.json"))),
            _ => return Err(format!("{key} is not a list of a mode")),
        };
        if !found.is_file() {
            return Err(format!("{shelf}/ has no entry named {name}"));
        }
        if !list.iter().any(|n| n == name) {
            list.push(name.to_string());
        }
    }
    Ok(list)
}

pub fn role_list_json(body: &str) -> Result<String, String> {
    let value = parse(body)?;
    let _lock = stack_lock()?;
    let role = text_of(&value, "role")?;
    check_name(role)?;
    let key = text_of(&value, "key")?;
    let stack = stack()?;
    let mut changes = Vec::new();
    let mut lists = Vec::new();
    for (mode, names) in targets(&value, role, "names")? {
        let list = listed_names(&stack, key, names)?;
        changes.push(change(role, &mode, |text| with_list(text, key, &list))?);
        lists.push(list);
    }
    save_all(&changes)?;
    Ok(json!({ "ok": true, "names": lists[0] }).to_string())
}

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

type KeyList = (Vec<String>, Option<(usize, usize)>);

pub(crate) fn key_list(text: &str, key: &str) -> Result<KeyList, String> {
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if trimmed.starts_with('[') {
            break;
        }
        if let Some(rest) = trimmed.strip_prefix(key)
            && rest.trim_start().starts_with('=')
        {
            let open = at + line.find('[').ok_or(format!("{key} is not a list"))?;
            let close = matching(text, open).ok_or(format!("the {key} list has no end"))?;
            let bad = || format!("{key} must be a list of names");
            let table: toml::Table =
                toml::from_str(&format!("{key} = {}\n", &text[open..=close])).map_err(|_| bad())?;
            let items = table[key]
                .as_array()
                .ok_or_else(bad)?
                .iter()
                .map(|v| v.as_str().map(str::to_string).ok_or_else(bad))
                .collect::<Result<Vec<_>, _>>()?;
            return Ok((items, Some((open, close + 1))));
        }
        at += line.len();
    }
    Ok((Vec::new(), None))
}

pub(crate) fn with_list(text: &str, key: &str, list: &[String]) -> Result<String, String> {
    let (_, span) = key_list(text, key)?;
    Ok(match span {
        Some((start, end)) => {
            let one_line = !text[start..end].contains('\n');
            format!(
                "{}{}{}",
                &text[..start],
                toml_array(list, one_line),
                &text[end..]
            )
        }
        None => {
            let at = first_table(text);
            let sep = if at > 0 && !text[..at].ends_with('\n') {
                "\n"
            } else {
                ""
            };
            format!(
                "{}{sep}{key} = {}\n{}",
                &text[..at],
                toml_array(list, true),
                &text[at..]
            )
        }
    })
}

pub(crate) fn add_to_list(full: &Path, path: &str, key: &str, name: &str) -> Result<(), String> {
    let text = fs::read_to_string(full).map_err(|e| format!("cannot read {path}: {e}"))?;
    let (mut list, _) = key_list(&text, key)?;
    if list.iter().any(|n| n == name) {
        return Ok(());
    }
    list.push(name.to_string());
    save(full, path, &with_list(&text, key, &list)?)
}

fn remove_from_list(full: &Path, path: &str, key: &str, name: &str) -> Result<(), String> {
    let text = fs::read_to_string(full).map_err(|e| format!("cannot read {path}: {e}"))?;
    let (list, span) = key_list(&text, key)?;
    if span.is_none() || !list.iter().any(|n| n == name) {
        return Ok(());
    }
    let list: Vec<String> = list.into_iter().filter(|n| n != name).collect();
    save(full, path, &with_list(&text, key, &list)?)
}

pub(crate) fn with_plugin(text: &str, entry: &str) -> Result<String, String> {
    let (spans, close) = plugin_spans(text)?;
    Ok(match spans.last() {
        Some(&(_, end)) => format!("{},\n{entry}{}", &text[..end], &text[end..]),
        None => format!(
            "{}\n{entry}\n  {}",
            text[..close].trim_end(),
            &text[close..]
        ),
    })
}

fn append_plugin(path: &str, entry: &str) -> Result<(), String> {
    let (full, text) = top_file(path)?;
    save(&full, path, &with_plugin(&text, entry)?)
}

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
    mode_name_free(name)?;
    plugin_name_free(name)?;
    let source = source_of("tools", name);
    let desc = Value::String(description.to_string());
    let plugin = json!({ "name": name, "description": description, "version": "0.1.0", "extensions": { "com.whykothari.whystack": { "plugin-type": "tool" } } });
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
        write_new(
            &dir.join("skills").join(name).join("agents/openai.yaml"),
            "policy:\n  allow_implicit_invocation: false\n",
        )?;
        append_plugin(CLAUDE_MARKETPLACE, &claude)?;
        append_plugin(CODEX_MARKETPLACE, &codex)
    })?;
    Ok(json!({ "ok": true, "path": format!("tools/{name}") }).to_string())
}

pub(crate) fn stack_lock() -> Result<crate::repo::RunLock, String> {
    crate::repo::stack_writer()
}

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

fn remove_plugin(path: &str, name: &str) -> Result<(), String> {
    let (full, text) = top_file(path)?;
    match without_plugin(&text, name)? {
        Some(new_text) => save(&full, path, &new_text),
        None => Ok(()),
    }
}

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

pub(crate) fn write_new(file: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = file.parent() {
        make_dir(parent)?;
    }
    write_file(file, text)
}

pub fn refresh_status_json() -> Result<String, String> {
    if !crate::shelf::on(&stack()?) {
        return Ok(json!({ "stale": [] }).to_string());
    }
    let out: Value = serde_json::from_str(&crate::repo::whystack(&["refresh", "--check"])?)
        .map_err(|e| e.to_string())?;
    let output = out["output"].as_str().unwrap_or_default();
    if out["ok"] != true {
        return Err(output.to_string());
    }
    let stale: Vec<&str> = output
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    Ok(json!({ "stale": stale }).to_string())
}

pub fn refresh_json(body: &str) -> Result<String, String> {
    let value = parse(body)?;
    let modes: Vec<&str> = match value["modes"].as_array() {
        Some(list) => list.iter().filter_map(Value::as_str).collect(),
        None => vec![text_of(&value, "role")?],
    };
    if modes.is_empty() {
        return Err("modes is empty".to_string());
    }
    for mode in &modes {
        check_name(mode)?;
    }
    crate::repo::whystack(&[&["refresh"][..], &modes].concat())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_each_mode_once() {
        let value = json!({ "mode": "a", "names": [1], "also": [{ "mode": "b", "names": [2] }, { "mode": "a", "names": [3] }] });
        let list = targets(&value, "r", "names").unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!((list[1].0.as_str(), list[1].1), ("b", &json!([2])));
        assert!(targets(&json!({ "also": [{ "mode": "../x" }] }), "r", "names").is_err());
        assert_eq!(targets(&json!({}), "r", "names").unwrap()[0].0, "r");
    }

    #[test]
    fn reads_an_inherit_list_as_toml() {
        let text = "inherit = [\n  'core', # a # note\n  \"a#b\",\n]\n[x]\ninherit = [\"no\"]\n";
        let (items, span) = key_list(text, "inherit").unwrap();
        assert_eq!(items, ["core", "a#b"]);
        let (open, end) = span.unwrap();
        assert_eq!(&text[open..end], "[\n  'core', # a # note\n  \"a#b\",\n]");
        assert!(key_list("inherit = [1]\n", "inherit").is_err());
        assert_eq!(
            key_list("[x]\n", "inherit").unwrap().0,
            Vec::<String>::new()
        );
    }

    #[test]
    fn takes_only_names_that_the_shelves_hold() {
        let dir = std::env::temp_dir().join(format!("whystack-rolelist-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("skills-registry/tdd")).unwrap();
        fs::create_dir_all(dir.join("mcp-registry")).unwrap();
        fs::write(dir.join("skills-registry/tdd/SKILL.md"), "x").unwrap();
        fs::write(dir.join("mcp-registry/notion.json"), "{}").unwrap();
        assert_eq!(
            listed_names(&dir, "skills", &json!(["tdd", "tdd"])).unwrap(),
            ["tdd"]
        );
        assert_eq!(
            listed_names(&dir, "mcp", &json!(["notion"])).unwrap(),
            ["notion"]
        );
        assert!(listed_names(&dir, "skills", &json!([])).unwrap().is_empty());
        assert!(listed_names(&dir, "skills", &json!(["pr"])).is_err());
        assert!(listed_names(&dir, "skills", &json!(["../tdd"])).is_err());
        assert!(listed_names(&dir, "inherit", &json!(["tdd"])).is_err());
        assert!(listed_names(&dir, "mcp", &json!("notion")).is_err());
        assert_eq!(
            listed_names(&dir, "plugins", &json!(["a@b", "a@b"])).unwrap(),
            ["a@b"]
        );
        assert!(listed_names(&dir, "plugins", &json!(["a"])).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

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
    fn finds_the_hook_block() {
        let text = "[claude]\na = 1\n\n[[claude.hooks.PreToolUse]]\nm = \"x\"\n\n[[claude.hooks.PreToolUse.hooks]]\nc = \"y\"\n\n[codex]\n";
        let (s, e) = block(text, "claude.hooks").unwrap().unwrap();
        assert!(text[s..e].starts_with("[[claude.hooks.PreToolUse]]"));
        assert!(text[e..].starts_with("[codex]"));
        assert!(block(text, "codex.hooks").unwrap().is_none());
    }
}
