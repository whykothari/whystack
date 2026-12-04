use super::*;

pub fn quoted(key: &str) -> Result<String, String> {
    if key.contains(['"', '\\', '\n']) {
        return Err(format!("the page cannot write the key {key}"));
    }
    Ok(format!("\"{key}\""))
}

pub fn set_line(text: &str, header: &str, key: &str, value: Option<&str>) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let head = format!("[{header}]");
    let want = header_of(&head);
    let Some(start) = lines.iter().position(|l| header_of(l) == want) else {
        let Some(value) = value else {
            return text.to_string();
        };
        let mut out = text.trim_end().to_string();
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        out.push_str(&format!("{head}\n{key} = {value}\n"));
        return out;
    };
    let end = lines[start + 1..]
        .iter()
        .position(|l| l.trim_start().starts_with('['))
        .map_or(lines.len(), |i| start + 1 + i);
    let is_key = |l: &str| {
        l.trim_start()
            .strip_prefix(key)
            .is_some_and(|rest| rest.trim_start().starts_with('='))
    };
    let at = (start + 1..end).find(|&i| is_key(&lines[i]));
    match (at, value) {
        (Some(i), Some(v)) => lines[i] = format!("{key} = {v}"),
        (None, Some(v)) => lines.insert(start + 1, format!("{key} = {v}")),
        (Some(i), None) => {
            lines.remove(i);
            let end = end - 1;
            let empty = lines[start + 1..end].iter().all(|l| {
                let t = l.trim();
                t.is_empty() || t.starts_with('#')
            });
            if empty {
                lines.drain(start..end);
                let blank = |l: Option<&String>| l.is_none_or(|l| l.trim().is_empty());
                if start > 0 && blank(lines.get(start - 1)) && blank(lines.get(start)) {
                    lines.remove(start - 1);
                }
            }
        }
        (None, None) => {}
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

pub static CONFIG: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub fn config_lock() -> std::sync::MutexGuard<'static, ()> {
    CONFIG.lock().unwrap_or_else(|p| p.into_inner())
}

pub fn toml_edit(
    path: &Path,
    table: &str,
    name: &str,
    key: &str,
    value: Option<Value>,
) -> Result<Option<String>, String> {
    let old = read_config(path)?;
    let bare = format!("{table}.{name}");
    let is_bare = name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    let keys: Vec<String> = table.split('.').chain([name]).map(str::to_string).collect();
    let header = if is_bare && old.lines().any(|l| header_of(l).as_ref() == Some(&keys)) {
        bare
    } else {
        format!("{table}.{}", quoted(name)?)
    };
    let literal = value.as_ref().map(Value::to_string);
    let new = set_line(&old, &header, key, literal.as_deref());
    let parsed: Value =
        toml::from_str(&new).map_err(|e| format!("the edit would break {}: {e}", short(path)))?;
    let got = &parsed[table][name][key];
    let want = value.unwrap_or(Value::Null);
    if *got != want {
        return Err(format!("the page could not set {key} in {}", short(path)));
    }
    Ok((new != old).then_some(new))
}

