use super::*;
use crate::device::DeviceState;
use crate::mode::{ModeAsk, ProjectMode, adapters::trusted_by_mode, project_modes};
use std::collections::BTreeSet;
use whystack_projects::workspace::allowed;
use whystack_stack::stack_files::{parse, text_of};
use whystack_stack::versions::mode_items;

struct Refresh {
    plugins: Vec<String>,
}

impl Job for Refresh {
    type State = DeviceState;

    fn kind(&self) -> &'static str {
        "refresh"
    }

    fn history(&self) -> &'static str {
        device::HISTORY
    }

    fn settles(&self) -> bool {
        true
    }

    fn run(&self, ctx: &mut Ctx<DeviceState>, _applying: bool) -> Result<(bool, Vec<String>), String> {
        ctx.out.extend(copy_stale(&ctx.env.stack));
        let old = plugins::outdated(&ctx.env, &self.plugins);
        let ok = old.is_empty() || plugins::register(ctx, Some(&old)).is_ok();
        Ok((ok, Vec::new()))
    }
}

pub(super) fn parts_of(stack: &Stack, mode: &str) -> Result<(BTreeSet<String>, Vec<String>), String> {
    Ok((mode_items(stack, mode), stack.mode_plugins(mode)?))
}

fn mode_key(stack: &Stack, mode: &str) -> Option<String> {
    Some(format!("roles/{}/{mode}", Stack::role_of(&stack.config_of(mode)?)))
}

pub(super) fn users<'a>(stack: &Stack, rows: &'a [ProjectMode], mode: &str) -> Vec<&'a ProjectMode> {
    let Some(key) = mode_key(stack, mode) else {
        return Vec::new();
    };
    rows.iter()
        .filter(|row| row.name.as_ref().is_some_and(|name| mode_items(stack, name).contains(&key)) && row.dir.is_dir())
        .collect()
}

fn again(row: &ProjectMode) -> ModeAsk {
    ModeAsk {
        name: row.name.clone(),
        dir: row.dir.clone(),
        only: row.approved.is_none(),
        no_trust: !trusted_by_mode(row),
        ..ModeAsk::default()
    }
}

pub(super) fn refresh_all(
    load: impl Fn() -> Result<Env, String>,
    rows: &[ProjectMode],
    mode: &str,
) -> Result<Value, String> {
    let env = load()?;
    let (_, plugins) = parts_of(&env.stack, mode)?;
    let users = users(&env.stack, rows, mode);
    let first = apply_with(env, &Refresh { plugins }, None);
    let mut out = vec![lines(&first.out)];
    let mut ok = first.ok;
    let mut failed = Vec::new();
    for row in users {
        let name = project::file_name(&row.dir);
        let done = match load() {
            Ok(env) => apply_with(env, &again(row), None),
            Err(e) => Outcome { out: vec![Line::Say(e)], ok: false, stale: false },
        };
        if done.ok {
            out.push(format!("whystack: updated {name}"));
        } else {
            ok = false;
            out.push(format!("whystack: could not update {name}:\n{}", lines(&done.out)));
            failed.push(name);
        }
    }
    out.retain(|text| !text.is_empty());
    Ok(json!({ "ok": ok, "output": out.join("\n"), "failed": failed }))
}

pub(super) fn answer(env: &Env, rows: &[ProjectMode], dir: &Path) -> Result<Value, String> {
    let mode = rows.iter().find(|row| row.dir == dir).and_then(|row| row.name.clone());
    let Some(mode) = mode.filter(|mode| env.stack.config_of(mode).is_some()) else {
        return Ok(json!({ "mode": null, "stale": false, "items": [], "projects": [] }));
    };
    let (keys, names) = parts_of(&env.stack, &mode)?;
    let items: Vec<Value> =
        pending(env).changes.iter().filter(|c| keys.contains(&c.key)).map(Change::to_json).collect();
    let copies = registry::on(&env.stack.root)
        && keys
            .iter()
            .filter_map(|key| key.strip_prefix("roles/")?.split('/').next_back())
            .any(|name| name != "core" && registry::mode_stale(&env.stack, name));
    let stale = !items.is_empty() || copies || !plugins::outdated(env, &names).is_empty();
    let projects: Vec<String> = users(&env.stack, rows, &mode)
        .into_iter()
        .filter(|row| row.dir != dir)
        .map(|row| project::file_name(&row.dir))
        .collect();
    Ok(json!({ "mode": mode, "stale": stale, "items": items, "projects": projects }))
}

fn rows() -> Result<Vec<ProjectMode>, String> {
    Ok(project_modes::store()?.as_ref().map(project_modes::all).transpose()?.unwrap_or_default())
}

pub fn project_json(dir: &str) -> Result<String, String> {
    answer(&Env::load()?, &rows()?, &allowed(dir)?).map(|value| value.to_string())
}

pub fn refresh_json(body: &str) -> Result<String, String> {
    let value = parse(body)?;
    let dir = allowed(text_of(&value, "dir")?)?;
    let _lock = stack_lock()?;
    let rows = rows()?;
    let mode = rows.iter().find(|row| row.dir == dir).and_then(|row| row.name.clone());
    refresh_all(Env::load, &rows, &mode.ok_or("this project has no mode")?).map(|answer| answer.to_string())
}

pub fn refresh_modes_json(body: &str) -> Result<String, String> {
    settle_now()?;
    registry::refresh_json(body)
}
