use super::adapters::marketplaces::MARKETPLACES;
use super::read_entries::{json_in, source_folder};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use whystack_base::{json_paths::pretty, whystack_folders::state_dir};
use whystack_stack::{
    Stack,
    plugins::{append_plugin, plugin_name_free, remove_plugin},
    registry::{self, SKILLS, lock},
    stack_files::{make_dir, no_links, save, top_file},
};

pub type Markets = [Vec<Value>; 2];

pub struct Item {
    pub kind: String,
    pub row: Option<lock::Row>,
    pub markets: Markets,
}

fn io(e: std::io::Error) -> String {
    format!("cannot change the registry item: {e}")
}

pub fn matching(stack: &Path, file: &str, kind: &str, name: &str) -> Vec<Value> {
    let prefix = format!("{kind}/{name}/");
    json_in(stack, file)["plugins"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| {
            if kind == "roles" { source_folder(p).is_some_and(|f| f.starts_with(&prefix)) } else { p["name"] == name }
        })
        .cloned()
        .collect()
}

fn path(kind: &str, name: &str) -> Result<PathBuf, String> {
    Ok(state_dir()?.join("backup").join(kind).join(name))
}

impl Item {
    fn store(&self, dir: &Path) -> Result<(), String> {
        let mut table = self.row.as_ref().map(lock::Row::fields).unwrap_or_default();
        table.insert("kind".into(), self.kind.clone().into());
        table.insert("markets".into(), serde_json::to_string(&self.markets).map_err(|e| e.to_string())?.into());
        fs::write(dir.join("lock.toml"), whystack_base::toml_text::to_toml(&serde_json::json!(table))).map_err(io)
    }

    fn load(dir: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(dir.join("lock.toml")).map_err(io)?;
        let table: toml::Table = toml::from_str(&text).map_err(|e| e.to_string())?;
        let field = |key: &str| table.get(key).and_then(toml::Value::as_str).ok_or("invalid item backup");
        let kind = field("kind")?.to_string();
        if !matches!(kind.as_str(), "roles" | "skills" | "mods" | "plugins" | "hooks")
            && !kind.strip_prefix("roles/").is_some_and(registry::safe)
        {
            return Err("invalid backup folder".into());
        }
        let row = table.contains_key("shop").then(|| lock::Row::from_fields(&table)).transpose()?;
        let markets = serde_json::from_str(field("markets")?).map_err(|e| e.to_string())?;
        Ok(Self { kind, row, markets })
    }

    fn stage(&self, from: &Path, temp: &Path) -> Result<(), String> {
        no_links(from)?;
        fs::create_dir_all(temp.parent().ok_or("missing backup folder")?).map_err(io)?;
        fs::create_dir(temp).map_err(io)?;
        if let Err(e) = self.store(temp).and_then(|_| fs::rename(from, temp.join("files")).map_err(io)) {
            let _ = fs::remove_dir_all(temp);
            return Err(e);
        }
        Ok(())
    }

    fn unregister(&self) -> Result<(), String> {
        for (file, list) in MARKETPLACES.into_iter().zip(&self.markets) {
            for entry in list {
                remove_plugin(file, entry["name"].as_str().ok_or("missing marketplace name")?)?;
            }
        }
        Ok(())
    }

    fn register(&self) -> Result<(), String> {
        for (file, entries) in MARKETPLACES.into_iter().zip(&self.markets) {
            for entry in entries {
                let text = pretty(entry).trim_end().lines().map(|l| format!("    {l}")).collect::<Vec<_>>().join("\n");
                append_plugin(file, &text)?;
            }
        }
        Ok(())
    }
}

fn refresh(stack: &Path) -> Result<(), String> {
    if registry::on(stack) {
        registry::refresh(&Stack::load(stack)?, &[])?;
    }
    Ok(())
}

fn keep_backup(temp: &Path, backup: &Path) -> Result<(), String> {
    let previous = temp.join("previous");
    if backup.exists() {
        fs::rename(backup, &previous).map_err(io)?;
    }
    if let Err(e) = fs::rename(temp, backup) {
        if previous.exists() {
            fs::rename(previous, backup).map_err(io)?;
        }
        return Err(io(e));
    }
    Ok(())
}

pub fn change(
    stack: &Path,
    name: &str,
    old: Option<&str>,
    incoming: Item,
    undo: bool,
    put: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(), String> {
    let dest = stack.join(&incoming.kind).join(name);
    no_links(&dest)?;
    let origin = old.map(|kind| stack.join(kind).join(name));
    if dest.exists() && origin.as_ref() != Some(&dest) {
        return Err(format!("{name} already exists"));
    }
    let rows = lock::read(stack)?;
    let mut next = rows.clone();
    let mut originals = Vec::new();
    if incoming.kind != SKILLS {
        for file in MARKETPLACES {
            let (full, text) = top_file(file)?;
            no_links(&full)?;
            originals.push((full, file, text));
        }
    }
    let backup = path(if undo { old.ok_or("missing item")? } else { &incoming.kind }, name)?;
    let temp = backup.with_file_name(format!(".{name}.pending"));
    let prior = old.map(|kind| Item {
        kind: kind.into(),
        row: next.remove(&format!("{kind}/{name}")),
        markets: if kind == SKILLS {
            Default::default()
        } else {
            MARKETPLACES.map(|file| matching(stack, file, kind, name))
        },
    });
    if let (Some(item), Some(from)) = (&prior, &origin) {
        item.stage(from, &temp)?;
    }
    let result = (|| {
        if let Some(item) = &prior {
            item.unregister()?;
        }
        for entry in incoming.markets.iter().flatten() {
            plugin_name_free(entry["name"].as_str().ok_or("missing plugin name")?)?;
        }
        make_dir(dest.parent().unwrap())?;
        put(&dest)?;
        incoming.register()?;
        if let Some(row) = &incoming.row {
            next.insert(format!("{}/{name}", incoming.kind), row.clone());
        }
        lock::write(stack, &next)?;
        refresh(stack)?;
        if prior.is_some() && !undo {
            keep_backup(&temp, &backup)?;
        }
        Ok::<_, String>(())
    })();
    if let Err(e) = result {
        if dest.exists() {
            if undo {
                fs::rename(&dest, backup.join("files")).map_err(io)?;
            } else {
                fs::remove_dir_all(&dest).map_err(io)?;
            }
        }
        if let Some(from) = origin {
            fs::rename(temp.join("files"), from).map_err(io)?;
            fs::remove_dir_all(temp).map_err(io)?;
        }
        for (full, file, text) in originals {
            save(&full, file, &text)?;
        }
        lock::write(stack, &rows)?;
        let _ = refresh(stack);
        return Err(e);
    }
    if undo {
        fs::remove_dir_all(temp).map_err(io)?;
        fs::remove_dir_all(backup).map_err(io)?;
    } else if prior.is_some() && backup.join("previous").exists() {
        fs::remove_dir_all(backup.join("previous")).map_err(io)?;
    }
    let _ = crate::versions::record(&Stack::load(stack)?, &state_dir()?);
    Ok(())
}

pub fn undo(stack: &Path, kind: &str, name: &str) -> Result<(), String> {
    let backup = path(kind, name)?;
    let item = Item::load(&backup)?;
    if (kind == SKILLS) != (item.kind == SKILLS) {
        return Err("wrong item backup".into());
    }
    change(stack, name, Some(kind), item, true, |dest| fs::rename(backup.join("files"), dest).map_err(io))
}
