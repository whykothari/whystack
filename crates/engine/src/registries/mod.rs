pub(crate) mod adapters;
mod backup;
mod copy_entry;
mod detail;
mod git_copy;
mod items;
mod read_entries;
mod skills_sh;

pub(crate) use adapters::marketplaces::MARKETPLACES;
pub(crate) use copy_entry::install_starter;
pub use copy_entry::pick;
pub use detail::{entry_json, icon};
pub(crate) use git_copy::stage;
pub use git_copy::{STAGING, cache_dir, refresh_old};
pub use items::{item_undo, item_undo_json, item_update, item_update_json};
pub use read_entries::{Entry, Kind, entries};
pub use skills_sh::{
    review_json as skills_sh_review_json, search_json as skills_sh_search_json, source_json as skills_sh_source_json,
};

use adapters::marketplaces::OFFICIAL;
use git_copy::{Record, fetch, record_of, remove_copy};
use serde_json::{Value, json};
use whystack_stack::Stack;
use whystack_stack::agent_settings::STACK_FILE;
use whystack_stack::find_stack::root;
use whystack_stack::registry::{
    Added, added_registries, git_address, ref_ok, registry_name_ok, with_registry, without_registry,
};
use whystack_stack::roles::{key_list, mode_names};
use whystack_stack::stack_files::{parse, save, stack_lock, text_of, toml_json, top_file};

pub const BUILT_IN: &str = "whystack";
pub const DEFAULT_STACK: &str = "https://github.com/whykothari/whystack-registry.git";

pub fn default_stack() -> String {
    std::env::var("WHYSTACK_DEFAULT_STACK").unwrap_or_else(|_| DEFAULT_STACK.to_string())
}

pub fn built_in() -> Vec<Added> {
    let own = Added { name: BUILT_IN.to_string(), url: default_stack(), git_ref: None, marketplace: false };
    let official = OFFICIAL.iter().map(|(name, url)| Added {
        name: name.to_string(),
        url: url.to_string(),
        git_ref: None,
        marketplace: true,
    });
    std::iter::once(own).chain(official).collect()
}

pub fn is_built_in(name: &str) -> bool {
    name == BUILT_IN || OFFICIAL.iter().any(|(n, _)| *n == name)
}

pub fn all() -> Result<Vec<Added>, String> {
    let settings = toml_json(&root()?.join(STACK_FILE)).unwrap_or(Value::Null);
    let mut list = built_in();
    list.extend(added_registries(&settings).into_iter().flatten().filter(|r| !is_built_in(&r.name)));
    Ok(list)
}

pub fn find(name: &str) -> Result<Added, String> {
    all()?.into_iter().find(|r| r.name == name).ok_or_else(|| format!("no registry is named {name}"))
}

pub fn update(name: &str) -> Result<Record, String> {
    fetch(&find(name)?)
}

fn users(name: &str) -> Result<Vec<String>, String> {
    let stack = Stack::load(&root()?)?;
    let end = format!("@{name}");
    let mut found = Vec::new();
    for mode in mode_names(&stack.root)? {
        let text = stack.config_of(&mode).and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
        let (plugins, _) = key_list(&text, "plugins").unwrap_or_default();
        found.extend(plugins.into_iter().filter(|p| p.ends_with(&end)).map(|p| format!("{mode} uses {p}")));
    }
    Ok(found)
}

fn repo_name(url: &str) -> String {
    url.trim_end_matches(".git").rsplit(['/', ':']).next().unwrap_or_default().to_string()
}

pub fn add(address: &str, git_ref: Option<&str>, name: Option<&str>) -> Result<Added, String> {
    add_with(address, git_ref, name, None)
}

fn add_with(address: &str, git_ref: Option<&str>, name: Option<&str>, spare: Option<&str>) -> Result<Added, String> {
    let (url, at) = git_address(address)?;
    let git_ref = git_ref.map(str::to_string).or(at);
    if git_ref.as_deref().is_some_and(|r| !ref_ok(r)) {
        return Err("the ref is not a branch, tag, or commit".to_string());
    }
    let known = all()?;
    if let Some(same) = known.iter().find(|r| r.url == url && r.git_ref == git_ref) {
        return Err(format!("{url} is already here. Its name is {}", same.name));
    }
    let new = git_copy::stage(&url, git_ref.as_deref())?;
    let shape = read_entries::shape(&new.dir())?;
    let own = shape.name.unwrap_or_else(|| repo_name(&url));
    let taken = |n: &str| known.iter().any(|r| r.name == n);
    let name = match (name, spare) {
        (Some(name), _) => name.to_string(),
        (None, Some(spare)) if !shape.marketplace && taken(&own) => spare.to_string(),
        _ => own.clone(),
    };
    if !registry_name_ok(&name) {
        return Err(format!("{name} is not a valid registry name. Give one with --name"));
    }
    if shape.marketplace && own != name {
        return Err(format!("this marketplace is named {own}, so its registry must have the same name"));
    }
    if known.iter().any(|r| r.name == name) {
        let hint =
            if shape.marketplace { "Remove the other one first" } else { "Give this one another name with --name" };
        return Err(format!("a registry named {name} is already here. {hint}"));
    }
    let row = Added { name, url, git_ref, marketplace: shape.marketplace };
    let _lock = stack_lock()?;
    let (full, text) = top_file(STACK_FILE)?;
    new.keep(&row)?;
    if let Err(e) = save(&full, STACK_FILE, &with_registry(&text, &row)) {
        remove_copy(&row.name)?;
        return Err(e);
    }
    Ok(row)
}

pub enum Removed {
    Done,
    InUse(Vec<String>),
}

pub fn remove(name: &str, yes: bool) -> Result<Removed, String> {
    if is_built_in(name) {
        return Err(format!("{name} is built in, so whystack keeps it"));
    }
    find(name)?;
    let used = users(name)?;
    if !yes && !used.is_empty() {
        return Ok(Removed::InUse(used));
    }
    let _lock = stack_lock()?;
    let (full, text) = top_file(STACK_FILE)?;
    save(&full, STACK_FILE, &without_registry(&text, name))?;
    remove_copy(name)?;
    Ok(Removed::Done)
}

pub fn list_json() -> Result<String, String> {
    let stack = Stack::load(&root()?)?;
    let rows = all()?;
    let updates = items::updates(&stack.root, &rows)?;
    let locked = whystack_stack::registry::lock::read(&stack.root).unwrap_or_default();
    let lists: Vec<Vec<Value>> = rows
        .iter()
        .map(|r| {
            let list = git_copy::copy_of(r).map(|dir| entries(&dir)).unwrap_or_default();
            list.iter()
                .map(|e| {
                    let mut value = e.to_json(&stack, &r.name);
                    let same_kind = |key: &str| match value["kind"].as_str() {
                        Some(kind @ ("skill" | "role")) => key.starts_with(&format!("{kind}s/")),
                        _ => !key.starts_with("skills/") && !key.starts_with("roles/"),
                    };
                    value["installed"] = json!(
                        locked.iter().any(|(key, row)| row.shop == r.name && row.entry == e.name && same_kind(key))
                    );
                    value
                })
                .collect()
        })
        .collect();
    let rows: Vec<Value> = rows
        .into_iter()
        .zip(lists)
        .map(|(r, entries)| {
            let record = record_of(&r);
            json!({
                "name": r.name, "source": r.url, "ref": r.git_ref, "builtIn": is_built_in(&r.name),
                "marketplace": r.marketplace, "commit": record.commit, "fetchedAt": record.at,
                "error": record.error, "entries": entries,
            })
        })
        .collect();
    Ok(json!({ "registries": rows, "updates":updates, "refreshing": git_copy::refreshing() }).to_string())
}

pub fn page_json() -> Result<String, String> {
    git_copy::refresh_in_background();
    list_json()
}

pub fn update_json(body: &str) -> Result<String, String> {
    let value = parse(body)?;
    let record = update(text_of(&value, "name")?)?;
    Ok(json!({ "ok": true, "commit": record.commit }).to_string())
}

pub fn add_json(body: &str) -> Result<String, String> {
    let value = parse(body)?;
    let text = |key: &str| value[key].as_str().map(str::trim).filter(|t| !t.is_empty());
    let row = add(text_of(&value, "url")?, text("ref"), text("name"))?;
    Ok(json!({ "ok": true, "name": row.name, "marketplace": row.marketplace }).to_string())
}

pub fn remove_json(body: &str) -> Result<String, String> {
    let value = parse(body)?;
    let answer = match remove(text_of(&value, "name")?, value["yes"] == json!(true))? {
        Removed::Done => json!({ "ok": true }),
        Removed::InUse(used) => json!({ "ok": false, "usedBy": used }),
    };
    Ok(answer.to_string())
}

pub fn pick_json(body: &str) -> Result<String, String> {
    let value = parse(body)?;
    copy_entry::install(
        text_of(&value, "registry")?,
        text_of(&value, "kind")?,
        text_of(&value, "name")?,
        value["replace"] == true,
        None,
    )
    .map(|answer| answer.to_string())
}

#[cfg(test)]
mod tests;
