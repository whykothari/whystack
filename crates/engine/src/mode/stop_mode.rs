use super::*;
use adapters::{ModeAdapter, OwnedFile};

pub(super) fn owned_files(owned: &ProjectMode) -> Vec<(OwnedFile, &Value)> {
    let writers = adapters::all().iter().filter_map(|w| Some((w.id(), w.settings()?, w.old(owned)?)));
    let lists = adapters::project_lists::EXTRA
        .into_iter()
        .filter_map(|(id, _)| Some((id, adapters::project_lists::extra(id), owned.old(id)?)));
    writers
        .chain(lists)
        .map(|(id, mut file, old)| {
            file.remove_empty |= owned.flag(id, "made");
            if let Some(depth) = owned.agent(id)["prune"].as_u64() {
                file.prune = (depth as usize).min(file.rel.matches('/').count());
            }
            (file, old)
        })
        .collect()
}

pub fn expect_none(ctx: &mut Ctx, dir: &Path, owned: &ProjectMode) -> Result<(), String> {
    for (file, old) in owned_files(owned) {
        let path = dir.join(file.rel);
        let have = ctx.read_json(&path)?;
        for entry in old.as_array().into_iter().flatten() {
            let at = json_paths::path_of(entry);
            let now = have.as_ref().and_then(|h| json_paths::get(h, &at)).cloned().unwrap_or(Value::Null);
            if entry.get("wrote").is_some_and(|w| *w != now) {
                ctx.say(format!(
                    "keeps {} in {}, because it changed after the mode wrote it",
                    at.join("."),
                    short(&path)
                ));
                continue;
            }
            let value = if entry.get("added").is_some() {
                adapters::project_lists::restore(entry, have.as_ref().and_then(|h| json_paths::get(h, &at)))
            } else {
                (entry["had"] == Value::Bool(true)).then(|| entry["value"].clone())
            };
            ctx.expect.push(crate::utils::run_context::Expect { path: path.clone(), at, value });
        }
    }
    let home = ctx.env.home.clone();
    for writer in adapters::all() {
        ctx.expect.extend(writer.gone(&home, dir, owned));
    }
    Ok(())
}

fn files_ready(ctx: &mut Ctx, dir: &Path, owned: &ProjectMode) -> Result<(), String> {
    let files: Vec<PathBuf> = owned_files(owned).iter().map(|(f, _)| dir.join(f.rel)).collect();
    for f in &files {
        if let Some(parent) = f.parent()
            && f.is_file()
            && !staged_files::writable(parent)
        {
            return Err(format!("{} is read-only, so whystack cannot undo the mode. Nothing changed", short(parent)));
        }
    }
    for f in &files {
        if !adapters::valid(ctx, f) {
            return Err(format!(
                "{} is not valid {}, so whystack cannot undo the mode. Fix the file, then run again",
                short(f),
                adapters::kind_of(f)
            ));
        }
    }
    Ok(())
}

pub fn undo_ready(ctx: &mut Ctx, dir: &Path, owned: &ProjectMode) -> Result<(), String> {
    for writer in adapters::all() {
        writer.ready(ctx, owned)?;
    }
    files_ready(ctx, dir, owned)
}

pub fn unuse(ctx: &mut Ctx, dir: &Path, owned: Option<&ProjectMode>) -> Result<(), String> {
    let Some(owned) = owned.filter(|o| o.has_mode()) else {
        return Ok(());
    };
    undo_ready(ctx, dir, owned)?;
    adapters::project_skills::unuse(ctx, dir, owned)?;
    for writer in adapters::all() {
        writer.unuse(ctx, dir, owned)?;
    }
    for (file, old) in owned_files(owned) {
        if ctx.view.exists(&dir.join(file.rel)) {
            adapters::put_back(ctx, dir, &file, old)?;
        }
    }
    ctx.set_owned(dir, None);
    Ok(())
}

fn seed_old(
    ctx: &Ctx,
    main: &Path,
    writer: &dyn ModeAdapter,
    values: Option<&Value>,
    row: Option<&ProjectMode>,
) -> Result<Option<Value>, String> {
    if writer.settings().is_none() {
        return Ok(None);
    }
    match (values, row) {
        (Some(values), _) => {
            let base = adapters::main_default(ctx, main, writer)?.unwrap_or(json!({}));
            Ok(Some(json_paths::keep_old(&base, &mode_values::keys_of(&values[writer.id()]))))
        }
        (None, Some(row)) => Ok(writer.old(row).cloned()),
        (None, None) => Ok(None),
    }
}

pub fn worktree_seed(ctx: &mut Ctx, dir: &Path, main: &Path) -> Result<(), String> {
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
        Some(mode_values::mode_values(ctx, &pick))
    });
    let main_row = ctx.owned(main)?.filter(|r| r.has_mode() && r.dir == main);
    if let Some(row) = &main_row {
        adapters::project_skills::unuse(ctx, dir, row)?;
        for (file, old) in owned_files(row) {
            if adapters::all()
                .iter()
                .any(|w| w.project_ids().is_empty() && w.settings().is_some_and(|f| f.rel == file.rel))
            {
                continue;
            }
            adapters::put_back(ctx, dir, &file, old)?;
        }
    }
    for writer in adapters::all().iter().filter(|w| w.project_ids().is_empty()) {
        let Some(old) = seed_old(ctx, main, *writer, from_copy.as_ref(), main_row.as_ref())? else {
            continue;
        };
        if let Some(file) = writer.settings()
            && ctx.view.exists(&dir.join(file.rel))
        {
            adapters::put_back(ctx, dir, &file, &old)?;
        }
    }
    Ok(())
}
