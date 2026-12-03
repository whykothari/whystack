use super::*;
use crate::stack::rules::strings;

fn forget(ctx: &mut Ctx, row: &Owned, note: Option<String>) -> Result<(), String> {
    let dir = row.dir.clone();
    let d = dir.display().to_string();
    let file = ctx.env.claude_json();
    if (!row.claude_mcp.is_empty() || !row.claude_off.is_empty())
        && let Ok(Some(mut value)) = ctx.read_json(&file)
        && !value["projects"][&d].is_null()
    {
        let entry = &mut value["projects"][&d];
        if let Some(servers) = entry.get_mut("mcpServers").and_then(Value::as_object_mut) {
            servers.retain(|k, _| !row.claude_mcp.contains(k));
        }
        if let Some(list) = entry.get("disabledMcpServers").filter(|v| !v.is_null()) {
            let rest: Vec<String> = strings(list)
                .into_iter()
                .filter(|n| !row.claude_off.contains(n))
                .collect();
            entry["disabledMcpServers"] = json!(rest);
        }
        if let Some(map) = entry.as_object_mut() {
            if map.get("mcpServers") == Some(&json!({})) {
                map.shift_remove("mcpServers");
            }
            if map.get("disabledMcpServers") == Some(&json!([])) {
                map.remove("disabledMcpServers");
            }
        }
        if value["projects"][&d] == json!({}) {
            jsonpath::del(&mut value, &["projects".into(), d.clone()]);
        }
        if ctx.write_json(&file, &value).is_err() {
            ctx.say(format!(
                "warning: whystack could not take the gone worktree {} out of {}",
                short(&dir),
                short(&file)
            ));
            return Err("forget".into());
        }
    }
    let codex = ctx.env.codex_home();
    if row.codex_trust && ctx.view.exists(&codex) {
        let Ok(Some(mut value)) = ctx.read_json(&codex) else {
            ctx.say(format!(
                "warning: {} is not valid TOML, so whystack kept the record of the gone worktree {}",
                short(&codex),
                short(&dir)
            ));
            return Err("forget".into());
        };
        if value["projects"][&d] == json!({ "trust_level": "trusted" }) {
            jsonpath::del(&mut value, &["projects".into(), d.clone()]);
            if value["projects"] == json!({}) {
                jsonpath::del(&mut value, &["projects".into()]);
            }
            ctx.write_json(&codex, &value)?;
        }
    }
    ctx.set_owned(&dir, None);
    if let Some(note) = note {
        ctx.say(note);
    }
    Ok(())
}

pub fn run(ctx: &mut Ctx, quiet: bool) -> Result<(), String> {
    ctx.project = "forget".to_string();
    for row in owned::all(&ctx.db)? {
        let row = row.open(|| record::key(&ctx.env.state)).unwrap_or(row);
        let Some(main) = row.worktree.clone() else {
            continue;
        };
        let dir = row.dir.clone();
        if !dir.is_absolute() {
            continue;
        }
        if top::worktree_gone(&dir, &main) {
            let note = (!quiet).then(|| {
                format!(
                    "the worktree {} is gone, so whystack removed its mode record",
                    short(&dir)
                )
            });
            let _ = forget(ctx, &row, note);
            continue;
        }
        let Some(id) = dir.is_dir().then(|| top::worktree_id(&dir)).flatten() else {
            continue;
        };
        match &row.id {
            None => {
                let mut row = row.clone();
                row.id = Some(id);
                ctx.set_owned(&dir, Some(row));
            }
            Some(old) if *old != id => {
                let note = (!quiet).then(|| {
                    format!(
                        "{} is a new worktree at the path of a gone one, so whystack removed the mode record of the old one",
                        short(&dir)
                    )
                });
                let _ = forget(ctx, &row, note);
            }
            _ => {}
        }
    }
    Ok(())
}

pub fn any_gone(db: &Connection) -> bool {
    owned::all(db).is_ok_and(|rows| {
        rows.iter().any(|r| {
            r.worktree.is_some()
                && (fs::symlink_metadata(&r.dir).is_err()
                    || r.id.is_none()
                    || r.id != top::worktree_id(&r.dir))
        })
    })
}
