use super::*;
use whystack_base::file_hash;

pub const HEAD: &str = "# whystack project config. mode picks the mode of this repo. Other keys change the mode for this repo only.";

fn lines_of(text: &str) -> Vec<String> {
    text.split_inclusive('\n').map(str::to_string).collect()
}

fn first_table(lines: &[String]) -> usize {
    lines
        .iter()
        .position(|l| l.trim_start().starts_with('['))
        .unwrap_or(lines.len())
}

fn key_line(line: &str, key: &str) -> bool {
    let rest = line.trim_start();
    let quoted = [format!("\"{key}\""), format!("'{key}'"), key.to_string()];
    quoted.iter().any(|k| {
        rest.strip_prefix(k.as_str())
            .is_some_and(|after| after.trim_start().starts_with('='))
    })
}

fn parse_table(text: &str, path: &Path) -> Result<Value, String> {
    whystack_base::toml_text::parse(text).map_err(|e| format!("{} is not valid TOML: {e}", path.display()))
}

pub fn json_list(names: &[String]) -> String {
    let parts: Vec<String> = names
        .iter()
        .map(|n| serde_json::to_string(n).unwrap_or_default())
        .collect();
    format!("[{}]", parts.join(", "))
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
    let mut want = parse_table(&old, file)?;
    let got = whystack_base::toml_text::parse(&text).ok();
    if let Value::Object(map) = &mut want {
        map.remove("mode");
        if new.is_some() {
            map.insert("mode".into(), json!(name));
        }
    }
    if got.as_ref() != Some(&want) {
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
    let new = (!names.is_empty()).then(|| format!("mcp_off = {}\n", json_list(names)));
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
    let mut want = parse_table(&old, file)?;
    if let Value::Object(map) = &mut want {
        map.remove("mcp_off");
        if !names.is_empty() {
            map.insert("mcp_off".into(), json!(names));
        }
    }
    if whystack_base::toml_text::parse(&text).ok().as_ref() != Some(&want) {
        return Err(format!(
            "whystack cannot set mcp_off in {} safely. Set mcp_off = {} at its top yourself.",
            file.display(),
            json_list(names)
        ));
    }
    ctx.view.write(file, &text)
}

fn header_end(text: &str) -> Option<usize> {
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let body = line.trim_end_matches('\n');
        if let Some(rest) = body.strip_prefix("[network]") {
            let rest = rest.trim_start();
            if rest.is_empty() || rest.starts_with('#') {
                return Some(at + body.len());
            }
        }
        at += line.len();
    }
    None
}

fn allow_span(body: &str) -> Option<(usize, usize)> {
    let mut at = 0;
    for line in body.split_inclusive('\n') {
        let lead = line.len() - line.trim_start_matches([' ', '\t']).len();
        let rest = &line[lead..];
        if let Some(after) = rest.strip_prefix("allow") {
            let after = after.trim_start();
            if let Some(after) = after.strip_prefix('=')
                && after.trim_start().starts_with('[')
            {
                let open = at + line.find('[')?;
                let close = open + body[open..].find(']')?;
                let mut end = close + 1;
                let tail = &body[end..];
                let line_end = tail.find('\n').map_or(tail.len(), |n| n + 1);
                let rest = tail[..line_end].trim_start_matches([' ', '\t']);
                if rest.is_empty() || rest.starts_with('#') || rest == "\n" {
                    end += line_end;
                }
                return Some((at, end));
            }
        }
        at += line.len();
    }
    None
}

pub fn project_allow(ctx: &mut Ctx, dir: &Path, domains: &[String]) -> Result<bool, String> {
    let file = dir.join(".whystack/config.toml");
    project_file(ctx, &file)?;
    let text = ctx.view.read(&file)?.unwrap_or_default();
    let parsed = parse_table(&text, &file)?;
    let have = whystack_stack::stack_files::strings(&parsed["network"]["allow"]);
    let dotted = text.lines().any(|l| {
        l.trim_start()
            .strip_prefix("network")
            .is_some_and(|r| r.trim_start().starts_with(['.', '=']))
    });
    let header = header_end(&text);
    if dotted && header.is_none() {
        return Err(format!(
            "{} sets network with a dotted key. Add the domain to that list yourself.",
            file.display()
        ));
    }
    let add: Vec<&String> = domains.iter().filter(|d| !have.contains(d)).collect();
    if add.is_empty() {
        return Ok(false);
    }
    let mut both: Vec<String> = have.iter().cloned().chain(add.into_iter().cloned()).collect();
    both.sort();
    both.dedup();
    let line = format!("allow = {}\n", json_list(&both));
    let out = match header {
        None => format!(
            "{text}{}\n[network]\n# The domains that agent shell commands in this repo can reach.\n{line}",
            if text.ends_with('\n') { "" } else { "\n" }
        ),
        Some(start) => {
            let rest = &text[start..];
            let mut end = text.len();
            let mut at = start;
            for (i, l) in rest.split_inclusive('\n').enumerate() {
                if i > 0 && l.trim_start_matches([' ', '\t']).starts_with('[') {
                    end = at;
                    break;
                }
                at += l.len();
            }
            let body = &text[start..end];
            let body = match allow_span(body) {
                Some((a, b)) => format!("{}{line}{}", &body[..a], &body[b..]),
                None => format!("{}\n{line}", body.trim_end_matches('\n')),
            };
            format!("{}{body}{}", &text[..start], &text[end..])
        }
    };
    let mut want = parsed;
    whystack_base::json_paths::set(&mut want, &["network".into(), "allow".into()], json!(both));
    if whystack_base::toml_text::parse(&out).ok() != Some(want) {
        return Err(format!(
            "whystack cannot add the domain to {} safely. Add it to [network] allow yourself.",
            file.display()
        ));
    }
    ctx.view.write(&file, &out)?;
    Ok(true)
}

pub fn file_sum(ctx: &mut Ctx, file: &Path) -> Option<String> {
    ctx.view
        .read(file)
        .ok()
        .flatten()
        .map(|t| file_hash::sha1(t.as_bytes()))
}

pub fn approval_sum(ctx: &mut Ctx, dir: &Path) -> String {
    let mut all = ctx
        .view
        .read(&dir.join(".whystack/config.toml"))
        .ok()
        .flatten()
        .unwrap_or_default();
    for f in project::codex_files(dir) {
        let text = ctx.view.read(&dir.join(&f)).ok().flatten().unwrap_or_default();
        all.push_str(&format!("\n{f}\n{text}"));
    }
    file_hash::sha1(all.as_bytes())
}
