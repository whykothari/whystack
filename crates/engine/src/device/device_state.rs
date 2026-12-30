use super::*;

#[derive(Default)]
pub struct DeviceState {
    pub(super) lists: BTreeMap<PathBuf, Value>,
    pub links: Option<BTreeMap<PathBuf, PathBuf>>,
    pub exact: bool,
    pub restored: Option<Value>,
}

pub fn owned_links(db: &Connection) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    let mut query = db.prepare("SELECT path, target FROM device_links").map_err(whystack_base::database::err)?;
    let rows = query
        .query_map([], |r| Ok((PathBuf::from(r.get::<_, String>(0)?), PathBuf::from(r.get::<_, String>(1)?))))
        .map_err(whystack_base::database::err)?;
    rows.collect::<Result<_, _>>().map_err(whystack_base::database::err)
}

impl DomainState for DeviceState {
    fn prepare_write(ctx: &Ctx, change: &staged_files::Change, write: &mut staged_files::Write) -> Result<(), String> {
        if let Some(data) = ctx.domain.lists.get(&write.path) {
            if write.entry.old_hash != whystack_base::file_hash::hash_of(&change.orig) {
                return Err(format!("{} changed. Run link again", short(&write.path)));
            }
            write.entry.kind = "skill-list".into();
            write.entry.data = Some(data.clone());
        }
        if ctx.domain.exact { exact_copy(ctx, change, write) } else { Ok(()) }
    }

    fn before(ctx: &Ctx) -> Option<Value> {
        let mut before = json!({"links": owned_links(&ctx.db).ok()?});
        for (key, value) in ctx.domain.restored.as_ref().and_then(Value::as_object).into_iter().flatten() {
            before[key] = value.clone();
        }
        Some(before)
    }

    fn save(ctx: &Ctx, tx: &Connection, _vault_key: Option<&[u8; 32]>) -> Result<(), String> {
        if ctx.domain.restored.is_some() {
            tx.execute("DELETE FROM day_one", []).map_err(whystack_base::database::err)?;
        }
        let Some(links) = &ctx.domain.links else {
            return Ok(());
        };
        save_links(tx, links)
    }
}

fn exact_copy(ctx: &Ctx, change: &staged_files::Change, write: &mut staged_files::Write) -> Result<(), String> {
    use crate::utils::secret_values::{secret_copy, secret_text};
    let (path, off) = (&write.path, whystack_base::encryption::off());
    let Some(data) = write.entry.data.as_mut().filter(|_| write.entry.kind == "keys") else { return Ok(()) };
    let secret = change.orig.as_deref().is_some_and(|text| secret_text(path, text));
    if !(off && secret) {
        data["exact"] = json!(true);
        data["old"] = json!(change.orig);
    }
    let found = secret_copy(path, data);
    if !off && (found.old || found.new) && change_history::key(&ctx.env.state).is_none() {
        return Err(format!("cannot keep an undo copy of {}: the Keychain did not give the vault key", short(path)));
    }
    Ok(())
}

pub fn restore(tx: &Connection, before: &Value) -> Result<(), String> {
    let pairs: Vec<(PathBuf, PathBuf)> = serde_json::from_value(before["links"].clone()).map_err(|e| e.to_string())?;
    save_links(tx, &pairs.into_iter().collect())
}

fn save_links(tx: &Connection, links: &BTreeMap<PathBuf, PathBuf>) -> Result<(), String> {
    tx.execute("DELETE FROM device_links", []).map_err(whystack_base::database::err)?;
    for (path, target) in links {
        tx.execute(
            "INSERT INTO device_links (path, target) VALUES (?1, ?2)",
            (path.to_string_lossy(), target.to_string_lossy()),
        )
        .map_err(whystack_base::database::err)?;
    }
    Ok(())
}
