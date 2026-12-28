use super::Kind;
use super::adapters::marketplaces::MANIFESTS;
use super::{copy_entry, git_copy, read_entries::source_folder};
use crate::versions;
use serde_json::{Value, json};
use std::path::Path;
use whystack_stack::find_stack::root;
use whystack_stack::plugins::plugin_folder;
use whystack_stack::registry::{Added, HOOKS, PLUGINS, SKILLS, lock, registry_name_ok};
use whystack_stack::stack_files::{names_in, parse, stack_lock, text_of};

pub fn validate(name: &str) -> Result<(), String> {
    if registry_name_ok(name) { Ok(()) } else { Err(format!("invalid item name {name}")) }
}

fn folder(kind: &str) -> Result<&'static str, String> {
    match kind {
        "plugin" | PLUGINS => Ok(PLUGINS),
        "hook" | HOOKS => Ok(HOOKS),
        "mod" | "mods" => Ok("mods"),
        "role" | "roles" => Ok("roles"),
        "skill" | SKILLS => Ok(SKILLS),
        _ => Err(format!("invalid item kind {kind}")),
    }
}

pub fn installed(stack: &Path, kind: &str, name: &str) -> Option<String> {
    if kind == SKILLS {
        return stack.join(SKILLS).join(name).exists().then(|| SKILLS.into());
    }
    if let Some(top) = plugin_folder(stack, name) {
        return Some(top.into());
    }
    let roles = stack.join("roles");
    if roles.join(name).is_dir() {
        return Some("roles".into());
    }
    names_in(&roles).into_iter().find(|r| roles.join(r).join(name).is_dir()).map(|r| format!("roles/{r}"))
}

pub fn clash(
    stack: &Path,
    old: &str,
    kind: &str,
    name: &str,
    row: &lock::Row,
    description: &str,
    pages: [Option<String>; 2],
) -> Result<Value, String> {
    let rows = lock::read(stack)?;
    let prior = rows.get(&format!("{old}/{name}"));
    let dir = stack.join(old).join(name);
    let desc = if old == SKILLS {
        let text = std::fs::read_to_string(dir.join("SKILL.md")).unwrap_or_default();
        whystack_stack::text_checks::frontmatter(&text, "description")
    } else {
        let base = if old == "roles" { dir.join(name) } else { dir };
        std::iter::once(copy_entry::plugin(stack, name))
            .chain(MANIFESTS.map(|f| super::read_entries::json_in(&base, f)))
            .find_map(|p| p["description"].as_str().map(str::to_owned))
            .unwrap_or_default()
    };
    Ok(json!({"ok":false,"clash":{
        "installed":{"kind":old.split('/').next(),"name":name,"shop":prior.map(|p|&p.shop),"commit":prior.map(|p|&p.commit),"description":desc,"page":pages[0]},
        "incoming":{"kind":kind,"name":name,"shop":row.shop,"commit":row.commit,"description":description,"page":pages[1]}
    }}))
}

pub fn updates(stack: &Path, shops: &[Added]) -> Result<Vec<Value>, String> {
    let mut out = Vec::new();
    let rows = lock::read(stack)?;
    for shop in shops {
        let Some(copy) = git_copy::copy_of(shop) else { continue };
        let catalog = super::read_entries::market(&copy);
        let commit = git_copy::record_of(shop).commit;
        for (key, row) in rows.iter().filter(|(_, row)| row.shop == shop.name) {
            let Some((kind, name)) = key.split_once('/') else { continue };
            if folder(kind).is_err()
                || validate(name).is_err()
                || validate(&row.entry).is_err()
                || !stack.join(key).is_dir()
            {
                continue;
            }
            let local = |folder: &str| {
                let commit = commit.as_deref()?;
                if !row.tree.is_empty() && (commit == row.commit || git_copy::tree(&copy, folder).ok()? == row.tree) {
                    return None;
                }
                Some(commit)
            };
            let offered = match kind {
                SKILLS => {
                    let found =
                        super::entries(&copy).into_iter().find(|e| e.kind == Kind::Skill && e.name == row.entry);
                    let Some(path) = found.and_then(|e| e.folder) else { continue };
                    local(&path)
                }
                "roles" => {
                    let path = format!("roles/{}", row.entry);
                    if !copy.join(&path).is_dir() {
                        continue;
                    }
                    local(&path)
                }
                _ => {
                    let Some(plugin) =
                        catalog["plugins"].as_array().and_then(|list| list.iter().find(|p| p["name"] == row.entry))
                    else {
                        continue;
                    };
                    if let Some(folder) = source_folder(plugin) {
                        local(&folder)
                    } else if matches!(plugin["source"]["source"].as_str(), Some("url" | "github" | "git-subdir")) {
                        plugin["source"]["sha"].as_str()
                    } else {
                        None
                    }
                }
            };
            if let Some(commit) = offered
                && commit != row.commit
            {
                out.push(json!({"kind":kind,"name":name,"shop":row.shop,"entry":row.entry,"commit":commit,"installedCommit":row.commit}));
            }
        }
    }
    Ok(out)
}

fn installed_kind(stack: &Path, kind: &str, name: &str) -> Result<&'static str, String> {
    if kind == "plugin"
        && let Some(top) = plugin_folder(stack, name)
    {
        return Ok(top);
    }
    folder(kind)
}

pub fn item_update(kind: &str, name: &str) -> Result<String, String> {
    validate(name)?;
    let kind = installed_kind(&root()?, kind, name)?;
    let key = format!("{kind}/{name}");
    let waits = versions::pending(&crate::Env::load()?).yours.into_iter().find(|item| item.row == key);
    if let Some(item) = waits {
        versions::settle_now()?;
        return Ok(json!({"ok":true,"changed":false,"said":versions::moved_text(&item, "is now")}).to_string());
    }
    let rows = lock::read(&root()?)?;
    let row = rows.get(&key).ok_or("this item is yours, so whystack cannot update it")?;
    copy_entry::install(&row.shop, kind, name, true, Some((kind, row))).map(|answer| answer.to_string())
}

pub fn item_undo(kind: &str, name: &str) -> Result<(), String> {
    validate(name)?;
    let _lock = stack_lock()?;
    let stack = root()?;
    super::backup::undo(&stack, installed_kind(&stack, kind, name)?, name)
}

pub fn item_update_json(body: &str) -> Result<String, String> {
    let value = parse(body)?;
    item_update(text_of(&value, "kind")?, text_of(&value, "name")?)
}

pub fn item_undo_json(body: &str) -> Result<String, String> {
    let value = parse(body)?;
    item_undo(text_of(&value, "kind")?, text_of(&value, "name")?)?;
    Ok(json!({"ok":true}).to_string())
}
