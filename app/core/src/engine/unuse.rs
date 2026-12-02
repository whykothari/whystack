use super::*;
use crate::stack::rules::strings;

fn cannot(what: String) -> Result<(), String> {
    Err(what)
}

fn valid_json(ctx: &mut Ctx, path: &Path) -> bool {
    !ctx.view.exists(path) || ctx.read_json(path).is_ok()
}

pub fn undo_ready(ctx: &mut Ctx, dir: &Path, owned: &Owned) -> Result<(), String> {
    let settings = dir.join(".claude/settings.local.json");
    let codex = dir.join(".codex/config.toml");
    let home_cfg = ctx.env.codex_home();
    if owned.codex_trust && ctx.view.exists(&home_cfg) {
        if ctx.read_json(&home_cfg).is_err() {
            return cannot("~/.codex/config.toml is not valid TOML, so whystack cannot undo the mode. Fix the file, then run again".into());
        }
        let new = ctx.env.home.join(".codex/config.toml.new");
        if new.exists() && !new.is_file() {
            return cannot("~/.codex/config.toml.new is in the way, so whystack cannot undo the mode. Remove it, then run again".into());
        }
        if !view::writable(&ctx.env.home.join(".codex")) {
            return cannot(
                "~/.codex is read-only, so whystack cannot undo the mode. Nothing changed".into(),
            );
        }
    }
    let claude = ctx.env.claude_json();
    if !owned.claude_off.is_empty() && !valid_json(ctx, &claude) {
        return cannot(format!(
            "{} is not valid JSON, so whystack cannot undo the mode. Fix the file, then run again",
            short(&claude)
        ));
    }
    let copilot = dir.join(crate::modediff::COPILOT);
    if !owned.copilot_off.is_empty() && !valid_json(ctx, &copilot) {
        return cannot(format!("{}/{} is not valid JSON, so whystack cannot undo the mode. Fix the file, then run again", short(dir), crate::modediff::COPILOT));
    }
    let cursor = ctx.env.cursor_file(dir);
    if !owned.cursor_off.is_empty()
        && ctx.view.exists(&cursor)
        && !matches!(ctx.read_json(&cursor), Ok(Some(Value::Array(_))))
    {
        return cannot(format!(
            "{} is not a JSON list, so whystack cannot undo the mode. Fix the file, then run again",
            short(&cursor)
        ));
    }
    for f in [&settings, &codex] {
        if let Some(parent) = f.parent()
            && f.is_file()
            && !view::writable(parent)
        {
            return cannot(format!(
                "{} is read-only, so whystack cannot undo the mode. Nothing changed",
                short(parent)
            ));
        }
    }
    if !owned.claude_mcp.is_empty() && runner::find("claude").is_none() {
        return cannot("whystack added MCP servers to Claude here, and claude is not on PATH, so whystack cannot undo the mode. Nothing changed".into());
    }
    for f in [&settings, &codex] {
        let new = PathBuf::from(format!("{}.new", f.display()));
        if new.exists() && !new.is_file() {
            return cannot(format!(
                "{} is in the way, so whystack cannot undo the mode. Remove it, then run again",
                short(&new)
            ));
        }
    }
    if !valid_json(ctx, &settings) {
        return cannot(format!(
            "{} is not valid JSON, so whystack cannot undo the mode. Fix the file, then run again",
            short(&settings)
        ));
    }
    if !valid_json(ctx, &codex) {
        return cannot(format!(
            "{} is not valid TOML, so whystack cannot undo the mode. Fix the file, then run again",
            short(&codex)
        ));
    }
    Ok(())
}

pub fn put_back_file(ctx: &mut Ctx, file: &Path, old: &Value, prune: usize) -> Result<(), String> {
    let Some(have) = ctx.read_json(file)? else {
        return Ok(());
    };
    let left = jsonpath::put_back(&have, old);
    if left == json!({}) && file.extension().is_some_and(|e| e == "toml") {
        ctx.view.remove(file)?;
        prune_dirs(ctx, file, prune);
        return Ok(());
    }
    ctx.write_json(file, &left)
}

pub fn prune_dirs(ctx: &mut Ctx, file: &Path, count: usize) {
    let mut at = file.to_path_buf();
    for _ in 0..count {
        match at.parent() {
            Some(p) => {
                ctx.view.rmdir(p);
                at = p.to_path_buf();
            }
            None => break,
        }
    }
}

fn mcp_server<'a>(value: &'a Option<Value>, dir: &str, server: &str) -> Option<&'a Value> {
    value.as_ref().and_then(|v| {
        v["projects"][dir]["mcpServers"]
            .get(server)
            .filter(|s| !s.is_null())
    })
}

pub fn unuse(
    ctx: &mut Ctx,
    dir: &Path,
    owned: Option<&Owned>,
    keep: Option<&Value>,
) -> Result<Vec<String>, String> {
    let Some(owned) = owned.filter(|o| o.has_mode()) else {
        return Ok(Vec::new());
    };
    undo_ready(ctx, dir, owned)?;
    let d = dir.display().to_string();
    let claude = ctx.env.claude_json();
    let mut kept = Vec::new();
    let mut left = Vec::new();
    for server in &owned.claude_mcp {
        let now = ctx.read_json(&claude).ok().flatten();
        if let Some(keep) = keep
            && let Some(want) = keep.get(server)
            && mcp_server(&now, &d, server) == Some(want)
        {
            kept.push(server.clone());
            continue;
        }
        if off::claude_remove(ctx, dir, server) {
            continue;
        }
        let now = ctx.read_json(&claude).ok().flatten();
        if now.is_none() || mcp_server(&now, &d, server).is_some() {
            left.push(server.clone());
        }
    }
    if !left.is_empty() {
        let mut row = owned.clone();
        row.claude_mcp = left.clone();
        ctx.set_owned(dir, Some(row));
        return Err(format!(
            "Claude did not take out these MCP servers of {}: {}. Fix it, then run again",
            short(dir),
            left.join(" ")
        ));
    }
    let settings = dir.join(".claude/settings.local.json");
    if let Some(old) = &owned.claude_old
        && ctx.view.exists(&settings)
    {
        put_back_file(ctx, &settings, old, 0)?;
    }
    let codex = dir.join(".codex/config.toml");
    if let Some(old) = &owned.codex_old
        && ctx.view.exists(&codex)
    {
        put_back_file(ctx, &codex, old, 1)?;
    }
    if !owned.claude_off.is_empty()
        && let Some(mut value) = ctx.read_json(&claude)?
    {
        let path: Vec<String> = vec!["projects".into(), d.clone(), "disabledMcpServers".into()];
        if let Some(list) = jsonpath::get(&value, &path).filter(|v| !v.is_null()) {
            let rest: Vec<String> = strings(list)
                .into_iter()
                .filter(|n| !owned.claude_off.contains(n))
                .collect();
            jsonpath::set(&mut value, &path, json!(rest));
            ctx.write_json(&claude, &value)?;
        }
    }
    let copilot = dir.join(crate::modediff::COPILOT);
    if !owned.copilot_off.is_empty()
        && let Some(mut value) = ctx.read_json(&copilot)?
    {
        if let Some(list) = value.get("disabledMcpServers").filter(|v| !v.is_null()) {
            let rest: Vec<String> = strings(list)
                .into_iter()
                .filter(|n| !owned.copilot_off.contains(n))
                .collect();
            if rest.is_empty() {
                jsonpath::del(&mut value, &["disabledMcpServers".into()]);
            } else {
                value["disabledMcpServers"] = json!(rest);
            }
        }
        if value == json!({}) {
            ctx.view.remove(&copilot)?;
            prune_dirs(ctx, &copilot, 2);
        } else {
            ctx.write_json(&copilot, &value)?;
        }
    }
    let cursor = ctx.env.cursor_file(dir);
    if !owned.cursor_off.is_empty()
        && let Some(value) = ctx.read_json(&cursor)?
    {
        let rest: Vec<String> = strings(&value)
            .into_iter()
            .filter(|n| !owned.cursor_off.contains(n))
            .collect();
        if rest.is_empty() {
            ctx.view.remove(&cursor)?;
            prune_dirs(ctx, &cursor, 1);
        } else {
            ctx.write_json(&cursor, &json!(rest))?;
        }
    }
    let home_cfg = ctx.env.codex_home();
    if owned.codex_trust
        && let Some(mut value) = ctx.read_json(&home_cfg)?
        && value["projects"][&d] == json!({ "trust_level": "trusted" })
    {
        jsonpath::del(&mut value, &["projects".into(), d.clone()]);
        if value["projects"] == json!({}) {
            jsonpath::del(&mut value, &["projects".into()]);
        }
        ctx.write_json(&home_cfg, &value)?;
    }
    ctx.set_owned(dir, None);
    Ok(kept)
}

pub fn worktree_seed(ctx: &mut Ctx, dir: &Path, main: &Path) -> Result<(), String> {
    let settings = dir.join(".claude/settings.local.json");
    let codex = dir.join(".codex/config.toml");
    let copy = dir.join(".whystack/config.toml");
    let copied = ctx
        .read_json(&copy)
        .ok()
        .flatten()
        .and_then(|v| v["mode"].as_str().map(str::to_string))
        .filter(|m| !m.is_empty());
    let copy_file = ctx.view.at(&copy)?;
    let stack = Stack::load(ctx.env.repo())?;
    let from_copy = copied.filter(|m| stack.config_of(m).is_some()).and_then(|m| {
        let cfg = stack.role_config(&m, Some(&copy_file)).ok()?;
        let pick = stack.role_pick(&m, &cfg, Some(&copy_file)).ok()?;
        values::mode_values(ctx, &m, &cfg, &pick, Some(&copy_file)).ok()
    });
    let (claude_old, codex_old) = if let Some(values) = from_copy {
        let base_claude = values::main_default(ctx, main, "claude")?;
        let base_codex = values::main_default(ctx, main, "codex")?;
        (
            Some(jsonpath::keep_old(&base_claude, &values::keys_of(&values["claude"]))),
            Some(jsonpath::keep_old(&base_codex, &values::keys_of(&values["codex"]))),
        )
    } else if let Some(row) = ctx.owned(main)?.filter(|r| r.has_mode() && r.dir == main) {
        (row.claude_old, row.codex_old)
    } else {
        return Ok(());
    };
    if let Some(old) = claude_old
        && ctx.view.exists(&settings)
    {
        put_back_file(ctx, &settings, &old, 0)?;
    }
    if let Some(old) = codex_old
        && ctx.view.exists(&codex)
    {
        put_back_file(ctx, &codex, &old, 1)?;
    }
    Ok(())
}
