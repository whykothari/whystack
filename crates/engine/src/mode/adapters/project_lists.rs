use super::*;

pub const EXTRA: [(&str, &str); 3] = [
    ("copilot.off", ".github/copilot/settings.local.json"),
    ("antigravity.skills", ".agents/skills.json"),
    ("pi.skills", ".pi/settings.json"),
];

pub fn extra(id: &str) -> OwnedFile {
    let rel = EXTRA.iter().find(|(key, _)| *key == id).unwrap().1;
    OwnedFile { rel, remove_empty: false, prune: 0 }
}

pub fn record(ctx: &Ctx, row: &mut ProjectMode, id: &str, file: &Path, made: bool, old: Value) {
    let mut entries = row.old(id).and_then(Value::as_array).cloned().unwrap_or_default();
    if entries.is_empty() {
        row.set(id, "made", made);
        row.set(id, "prune", depth(ctx, &row.dir, file));
    }
    entries.extend(old.as_array().into_iter().flatten().cloned());
    row.set(id, "old", entries);
}

pub fn depth(ctx: &Ctx, dir: &Path, file: &Path) -> usize {
    file.ancestors().skip(1).take_while(|p| *p != dir && (absent(p) || ctx.view.rmdirs.iter().any(|d| d == p))).count()
}

pub fn append(
    ctx: &mut Ctx,
    row: &mut ProjectMode,
    id: &str,
    file: &OwnedFile,
    key: &str,
    values: Vec<Value>,
) -> Result<Vec<Value>, String> {
    if values.is_empty() {
        return Ok(vec![]);
    }
    let path = file.checked_path(&row.dir)?;
    let original = ctx.read_json(&path)?;
    let made = original.is_none();
    let mut have = original.unwrap_or(json!({}));
    let had = have.get(key).is_some();
    if !have.is_object() || had && !have[key].is_array() {
        return Err(format!("{} needs a list for {key}", short(&path)));
    }
    let mut list = have[key].as_array().cloned().unwrap_or_default();
    let mut added = Vec::new();
    for item in values {
        if !list.contains(&item) {
            list.push(item.clone());
            added.push(item);
        }
    }
    if !added.is_empty() {
        have[key] = Value::Array(list);
        ctx.write_json(&path, &have)?;
        record(ctx, row, id, &path, made, json!([{"path":[key],"had":had,"added":added}]));
    }
    Ok(added)
}

pub fn restore(entry: &Value, now: Option<&Value>) -> Option<Value> {
    let mut list = now?.as_array()?.clone();
    for item in entry["added"].as_array()? {
        if let Some(at) = list.iter().position(|v| v == item) {
            list.remove(at);
        }
    }
    (entry["had"] == true || !list.is_empty()).then_some(Value::Array(list))
}
