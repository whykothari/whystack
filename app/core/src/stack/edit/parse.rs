use super::*;

pub const MAX_FILE: usize = 512 * 1024;

pub const STACK_FILE: &str = "agents/stack.toml";
pub const CLAUDE_MARKETPLACE: &str = ".claude-plugin/marketplace.json";
pub const CODEX_MARKETPLACE: &str = ".agents/plugins/marketplace.json";
pub const TEXT_TYPES: [&str; 8] = ["md", "toml", "json", "yaml", "yml", "py", "sh", "txt"];

pub fn parse(body: &str) -> Result<Value, String> {
    serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))
}

pub fn text_of<'a>(value: &'a Value, key: &str) -> Result<&'a str, String> {
    value[key]
        .as_str()
        .ok_or_else(|| format!("{key} is missing"))
}

pub fn check_name(name: &str) -> Result<(), String> {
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

pub fn stack_path(path: &str) -> Result<PathBuf, String> {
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

pub fn make_dir(dir: &Path) -> Result<(), String> {
    no_links(dir)?;
    fs::create_dir_all(dir).map_err(|e| format!("cannot make {}: {e}", in_repo(dir)))
}

pub fn in_repo(path: &Path) -> String {
    let root = root().unwrap_or_default();
    path.strip_prefix(&root)
        .unwrap_or(path)
        .display()
        .to_string()
}

pub fn write_file(file: &Path, text: &str) -> Result<(), String> {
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

pub fn save(full: &Path, path: &str, text: &str) -> Result<(), String> {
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

pub fn owner_dir(owner: &str) -> Result<PathBuf, String> {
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

pub fn yaml_quote(text: &str) -> String {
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

pub fn header(line: &str) -> Option<&str> {
    let line = line.trim();
    let inner = line
        .strip_prefix("[[")
        .and_then(|l| l.split("]]").next())
        .or_else(|| line.strip_prefix('[').and_then(|l| l.split(']').next()))?;
    Some(inner.trim())
}

pub fn table_body(text: &str, table: &str) -> Option<(usize, usize)> {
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

pub fn toml_array(items: &[String], one_line: bool) -> String {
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

pub fn set_off(text: &str, table: &str, off: &[String]) -> Result<String, String> {
    let new_line = |one_line| format!("off = {}", toml_array(off, one_line));
    let Some((start, end)) = table_body(text, table) else {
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

pub fn matching(text: &str, open: usize) -> Option<usize> {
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

pub fn stack_file() -> Result<(PathBuf, String), String> {
    let full = stack()?.join(STACK_FILE);
    if !crate::repo::is_plain_file(&stack()?, &full) {
        return Err(format!(
            "{STACK_FILE} is not a plain file in the stack, so the page does not read it"
        ));
    }
    let text = fs::read_to_string(&full).map_err(|e| format!("cannot read {STACK_FILE}: {e}"))?;
    Ok((full, text))
}
