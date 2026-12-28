use super::*;
use whystack_base::file_hash;
use whystack_stack::text_checks::toml_array;

pub const HEAD: &str =
    "# whystack project config. mode picks the mode of this repo. Other keys change the mode for this repo only.";

fn lines_of(text: &str) -> Vec<String> {
    text.split_inclusive('\n').map(str::to_string).collect()
}

fn first_table(lines: &[String]) -> usize {
    lines.iter().position(|l| l.trim_start().starts_with('[')).unwrap_or(lines.len())
}

fn key_line(line: &str, key: &str) -> bool {
    let rest = line.trim_start();
    let quoted = [format!("\"{key}\""), format!("'{key}'"), key.to_string()];
    quoted.iter().any(|k| rest.strip_prefix(k.as_str()).is_some_and(|after| after.trim_start().starts_with('=')))
}

fn parse_table(text: &str, path: &Path) -> Result<Value, String> {
    whystack_base::toml_text::parse(text).map_err(|e| format!("{} is not valid TOML: {e}", path.display()))
}

fn only_key_changed(old: &str, text: &str, file: &Path, key: &str, value: Option<Value>) -> Result<bool, String> {
    let mut want = parse_table(old, file)?;
    if let Value::Object(map) = &mut want {
        map.remove(key);
        map.extend(value.map(|value| (key.to_string(), value)));
    }
    Ok(whystack_base::toml_text::parse(text).ok() == Some(want))
}

pub fn project_file(ctx: &mut Ctx, file: &Path) -> Result<(), String> {
    if !ctx.view.exists(file) {
        ctx.view.write_mode(file, &format!("{HEAD}\n"), 0o644)?;
    }
    Ok(())
}

pub fn set_mode(ctx: &mut Ctx, file: &Path, name: &str, check: bool) -> Result<(), String> {
    if check && !ctx.view.exists(file) {
        return Ok(());
    }
    project_file(ctx, file)?;
    let old = ctx.view.read(file)?.unwrap_or_default();
    let mut lines = lines_of(&old);
    let top = first_table(&lines);
    let at = (0..top).find(|&i| key_line(&lines[i], "mode"));
    let new = (name != "none").then(|| format!("mode = \"{name}\"\n"));
    match (at, &new) {
        (Some(i), Some(line)) => lines[i] = line.clone(),
        (Some(i), None) => {
            lines.remove(i);
        }
        (None, Some(line)) => {
            let mut head = 0;
            while head < top && lines[head].trim_start().starts_with('#') {
                head += 1;
            }
            lines.insert(head, line.clone());
        }
        (None, None) => {}
    }
    let text = lines.concat();
    if !only_key_changed(&old, &text, file, "mode", new.map(|_| json!(name)))? {
        return Err(format!(
            "whystack cannot set the mode in {} safely. Set mode = \"{name}\" at its top yourself.",
            file.display()
        ));
    }
    if check {
        return Ok(());
    }
    if text.lines().all(|l| l.trim().is_empty() || l.trim() == HEAD) {
        ctx.view.remove(file)?;
        if let Some(parent) = file.parent() {
            ctx.view.rmdir(parent);
        }
        return Ok(());
    }
    ctx.view.write(file, &text)
}

pub fn set_mcp_off(ctx: &mut Ctx, file: &Path, names: &[String]) -> Result<(), String> {
    project_file(ctx, file)?;
    let old = ctx.view.read(file)?.unwrap_or_default();
    let mut lines = lines_of(&old);
    let top = first_table(&lines);
    let at = (0..top).find(|&i| key_line(&lines[i], "mcp_off"));
    let new = (!names.is_empty()).then(|| format!("mcp_off = {}\n", toml_array(names, true)));
    if let Some(at) = at {
        let mut end = at + 1;
        while end < top && whystack_base::toml_text::parse(&lines[at..end].concat()).is_err() {
            end += 1;
        }
        let with: Vec<String> = new.clone().into_iter().collect();
        lines.splice(at..end, with);
    } else if let Some(line) = &new {
        if top == lines.len()
            && let Some(last) = lines.last_mut()
            && !last.ends_with('\n')
        {
            last.push('\n');
        }
        lines.insert(top, line.clone());
    }
    let text = lines.concat();
    if !only_key_changed(&old, &text, file, "mcp_off", new.map(|_| json!(names)))? {
        return Err(format!(
            "whystack cannot set mcp_off in {} safely. Set mcp_off = {} at its top yourself.",
            file.display(),
            toml_array(names, true)
        ));
    }
    ctx.view.write(file, &text)
}

pub fn file_sum(ctx: &mut Ctx, file: &Path) -> Option<String> {
    ctx.view.read(file).ok().flatten().map(|t| file_hash::sha1(t.as_bytes()))
}

pub fn bytes_sum(ctx: &mut Ctx, file: &Path) -> Option<String> {
    match ctx.view.read(file).ok().flatten() {
        Some(text) => Some(file_hash::sha256(text.as_bytes())),
        None => fs::read(file).ok().map(|bytes| file_hash::sha256(&bytes)),
    }
}

pub fn approval_sum(ctx: &mut Ctx, dir: &Path) -> String {
    let mut all = ctx.view.read(&dir.join(".whystack/config.toml")).ok().flatten().unwrap_or_default();
    for f in project::codex_files(dir) {
        let text = bytes_sum(ctx, &dir.join(&f)).unwrap_or_default();
        all.push_str(&format!("\n{f}\n{text}"));
    }
    file_hash::sha1(all.as_bytes())
}
