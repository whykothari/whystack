use super::*;

#[derive(Default)]
pub struct DeviceState {
    pub links: Option<BTreeMap<PathBuf, PathBuf>>,
}

pub fn owned_links(db: &Connection) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    let mut query = db.prepare("SELECT path, target FROM device_links").map_err(whystack_base::database::err)?;
    let rows = query
        .query_map([], |r| Ok((PathBuf::from(r.get::<_, String>(0)?), PathBuf::from(r.get::<_, String>(1)?))))
        .map_err(whystack_base::database::err)?;
    rows.collect::<Result<_, _>>().map_err(whystack_base::database::err)
}

impl DomainState for DeviceState {
    fn save(ctx: &Ctx, tx: &Connection, _vault_key: Option<&[u8; 32]>) -> Result<(), String> {
        let Some(links) = &ctx.domain.links else {
            return Ok(());
        };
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
}
