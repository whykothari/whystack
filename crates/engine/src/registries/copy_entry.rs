use super::adapters::marketplaces::MARKETPLACES;
use super::read_entries::{json_in, local_path, market};
use super::{Entry, Kind, backup, entries, git_copy, items};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use whystack_base::run_program::{self, Spec};
use whystack_base::toml_text::quote;
use whystack_stack::find_stack::root;
use whystack_stack::plugins::plugin_names;
use whystack_stack::registry::{Added, HOOKS, PLUGINS, SKILLS, git_address, lock, ref_ok};
use whystack_stack::stack_files::{check_syntax, strings};

const SOURCE: &str = "SOURCE.toml";
const MAX_FILES: usize = 2000;

fn copy_folder(from: &Path, to: &Path, left: &mut usize) -> Result<(), String> {
    fs::create_dir(to).map_err(|e| format!("cannot create {}: {e}", to.display()))?;
    let read = |e: std::io::Error| format!("cannot read {}: {e}", from.display());
    for entry in fs::read_dir(from).map_err(read)? {
        let entry = entry.map_err(read)?;
        let kind = entry.file_type().map_err(read)?;
        let place = to.join(entry.file_name());
        if kind.is_dir() && entry.file_name() != ".git" {
            copy_folder(&entry.path(), &place, left)?;
        } else if kind.is_file() {
            *left = left.checked_sub(1).ok_or_else(|| format!("the entry has more than {MAX_FILES} files"))?;
            fs::copy(entry.path(), &place).map_err(|e| format!("cannot copy {}: {e}", place.display()))?;
        }
    }
    Ok(())
}

fn note_source(url: &str, commit: &str, folder: &str, to: &Path) -> Result<(), String> {
    let file = to.join(SOURCE);
    let old: toml::Table = fs::read_to_string(&file).ok().and_then(|t| toml::from_str(&t).ok()).unwrap_or_default();
    if old.contains_key("commit") {
        return Ok(());
    }
    let repo = url.trim_start_matches("https://github.com/").trim_end_matches(".git");
    let day = run_program::run_ok(Spec::new("date").arg("+%Y-%m-%d")).unwrap_or_default();
    let mut text = format!(
        "source = {}\ncommit = {}\npinned = {}\n",
        quote(format!("{repo}/{folder}").trim_end_matches('/')),
        quote(commit),
        day.trim()
    );
    for key in ["license", "author"] {
        if let Some(value) = old.get(key).and_then(toml::Value::as_str) {
            text.push_str(&format!("{key} = {}\n", quote(value)));
        }
    }
    check_syntax(SOURCE, &text)?;
    whystack_base::safe_write::write(&file, text, None).map_err(|e| format!("cannot write {SOURCE}: {e}"))
}

pub(super) fn page(url: &str, folder: &str, commit: &str) -> Option<String> {
    let repo = url.strip_prefix("https://")?.trim_end_matches(".git");
    if !repo.starts_with("github.com/") {
        return Some(format!("https://{repo}"));
    }
    Some(format!("https://{repo}/tree/{commit}/{folder}").trim_end_matches('/').to_owned())
}

fn installed_page(kind: &str, row: &lock::Row) -> Option<String> {
    let shop = super::find(&row.shop).ok()?;
    let copy = git_copy::copy_of(&shop)?;
    let (entry, _) = lookup(&copy, kind, &row.entry).ok()?;
    if let Some(folder) = &entry.folder {
        return page(&shop.url, folder, &row.commit);
    }
    let source = &plugin(&copy, &row.entry)["source"];
    match source["source"].as_str()? {
        "github" => page(&format!("https://github.com/{}", source["repo"].as_str()?), "", &row.commit),
        "url" => page(source["url"].as_str()?, "", &row.commit),
        "git-subdir" => page(source["url"].as_str()?, source["path"].as_str()?.trim_start_matches("./"), &row.commit),
        _ => None,
    }
}

pub fn plugin(copy: &Path, name: &str) -> Value {
    market(copy)["plugins"]
        .as_array()
        .and_then(|list| list.iter().find(|p| p["name"] == name))
        .cloned()
        .unwrap_or_default()
}

struct Source {
    url: String,
    folder: String,
    commit: String,
    staged: Option<git_copy::Staged>,
}

impl Source {
    fn row(&self, copy: &Path, shop: &Added, entry: &str) -> Result<lock::Row, String> {
        let tree = if self.staged.is_none() { git_copy::tree(copy, &self.folder)? } else { String::new() };
        Ok(lock::Row { shop: shop.name.clone(), entry: entry.into(), commit: self.commit.clone(), tree })
    }

    fn put(&self, from: &Path, to: &Path) -> Result<(), String> {
        let mut left = MAX_FILES;
        copy_folder(from, to, &mut left)?;
        if self.folder.starts_with("roles/") {
            return Ok(());
        }
        note_source(&self.url, &self.commit, &self.folder, to)
    }

    fn resolve(shop: &Added, entry: &Entry, source: &Value) -> Result<Self, String> {
        if let Some(folder) = &entry.folder {
            let commit = git_copy::record_of(shop).commit.ok_or("missing shop commit")?;
            return Ok(Self { url: shop.url.clone(), folder: folder.clone(), commit, staged: None });
        }
        let field = |key: &str| source[key].as_str().ok_or_else(|| format!("missing {key} in source"));
        let (url, folder) = match source["source"].as_str() {
            Some("github") => {
                let repo = field("repo")?;
                let (url, at) = git_address(repo)?;
                if at.is_some() || !url.starts_with("https://github.com/") {
                    return Err("invalid GitHub repository".into());
                }
                (format!("{url}.git"), String::new())
            }
            Some("url" | "git-subdir") => {
                let url = field("url")?;
                if !url.starts_with("file:///") {
                    git_address(url)?;
                }
                let folder = if source["source"] == "git-subdir" {
                    local_path(field("path")?).ok_or("invalid plugin path")?
                } else {
                    String::new()
                };
                (url.to_owned(), folder)
            }
            _ => return Err("whystack cannot install this source type yet".into()),
        };
        let at = source["sha"].as_str().or_else(|| source["ref"].as_str());
        if at.is_some_and(|r| !ref_ok(r)) {
            return Err("invalid plugin ref".into());
        }
        let staged = git_copy::checkout(&url, at, &git_copy::pattern(&folder))?;
        Ok(Self { url, folder, commit: staged.commit.clone(), staged: Some(staged) })
    }

    fn materialize(&self, copy: &Path) -> Result<PathBuf, String> {
        let dir = if let Some(stage) = &self.staged {
            stage.dir()
        } else {
            git_copy::expand(copy, &[&self.folder])?;
            copy.to_owned()
        };
        self.folder_in(&dir)
    }

    fn folder_in(&self, dir: &Path) -> Result<PathBuf, String> {
        let path = dir.join(&self.folder);
        let real = fs::canonicalize(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        if !real.is_dir() || real != fs::canonicalize(dir).map_err(|e| e.to_string())?.join(&self.folder) {
            return Err("plugin folder is outside the repository".into());
        }
        Ok(real)
    }
}

fn marketplaces(copy: &Path, kind: &str, name: &str, entry: &str, plugin: &Value) -> backup::Markets {
    MARKETPLACES.map(|file| {
        if kind == SKILLS || (kind == "mods" && file == MARKETPLACES[1]) {
            return vec![];
        }
        if kind == "roles" {
            return backup::matching(copy, file, kind, name);
        }
        let mut item = json_in(copy, file)["plugins"]
            .as_array()
            .and_then(|list| list.iter().find(|p| p["name"] == entry))
            .unwrap_or(plugin)
            .clone();
        let path = format!("./{kind}/{name}");
        item["name"] = json!(name);
        item["source"] = if file == MARKETPLACES[0] { json!(path) } else { json!({"source":"local","path":path}) };
        vec![item]
    })
}

fn lookup(copy: &Path, kind: &str, name: &str) -> Result<(Entry, &'static str), String> {
    lookup_in(&entries(copy), copy, kind, name)
}

fn lookup_in(all: &[Entry], copy: &Path, kind: &str, name: &str) -> Result<(Entry, &'static str), String> {
    if kind == "roles" && copy.join("roles").join(name).is_dir() {
        return Ok((
            Entry {
                kind: Kind::Plugin,
                name: name.into(),
                version: None,
                description: String::new(),
                from: None,
                folder: Some(format!("roles/{name}")),
                icon: None,
                brings: Vec::new(),
            },
            "roles",
        ));
    }
    let wanted = match kind {
        "skill" | SKILLS => Kind::Skill,
        "plugin" | PLUGINS | HOOKS | "mods" => Kind::Plugin,
        _ => return Err(format!("cannot install {kind}")),
    };
    let entry = all
        .iter()
        .find(|e| e.name == name && e.kind == wanted && e.from.is_none())
        .cloned()
        .ok_or_else(|| format!("no {kind} named {name}"))?;
    let top = match (wanted, entry.folder.as_deref().and_then(|p| p.split('/').next())) {
        (Kind::Skill, _) => SKILLS,
        (_, Some(HOOKS)) => HOOKS,
        (_, Some("mods")) => "mods",
        _ => PLUGINS,
    };
    Ok((entry, top))
}

pub(crate) fn install_starter(
    stage: &git_copy::Staged,
    stack: &Path,
    shop: &Added,
    items: &[(&str, String)],
) -> Result<Vec<backup::Markets>, String> {
    let copy = stage.dir();
    let all = entries(&copy);
    let mut found = Vec::new();
    for (kind, name) in items {
        items::validate(name)?;
        let (entry, top) = lookup_in(&all, &copy, kind, name)?;
        let folder = entry.folder.ok_or("starter items must come from the shop")?;
        let source = Source { url: shop.url.clone(), folder, commit: stage.commit.clone(), staged: None };
        found.push((source, top, name));
    }
    let folders: Vec<&str> = found.iter().map(|(source, ..)| source.folder.as_str()).collect();
    git_copy::expand(&copy, &folders)?;
    let trees = git_copy::trees(&copy, &folders)?;
    let mut rows = lock::read(stack)?;
    let mut markets = Vec::new();
    for ((source, top, name), tree) in found.iter().zip(trees) {
        source.put(&source.folder_in(&copy)?, &stack.join(top).join(name))?;
        let row = lock::Row { shop: shop.name.clone(), entry: name.to_string(), commit: source.commit.clone(), tree };
        rows.insert(format!("{top}/{name}"), row);
        markets.push(marketplaces(&copy, top, name, name, &plugin(&copy, name)));
    }
    lock::write(stack, &rows)?;
    Ok(markets)
}

pub fn install(
    registry: &str,
    kind: &str,
    name: &str,
    replace: bool,
    update: Option<(&str, &lock::Row)>,
) -> Result<Value, String> {
    let _lock = whystack_stack::stack_files::stack_lock()?;
    let stack = root()?;
    items::validate(name)?;
    let shop = super::find(registry)?;
    let entry_name = update.map_or(name, |(_, row)| row.entry.as_str());
    items::validate(entry_name)?;
    if let Some((old_kind, row)) = update {
        if lock::read(&stack)?.get(&format!("{old_kind}/{name}")) != Some(row)
            || !stack.join(old_kind).join(name).is_dir()
        {
            return Err("the installed item changed".into());
        }
        git_copy::fetch(&shop)?;
    }
    let _cache = git_copy::hold_cache();
    let copy = git_copy::copy_of(&shop).ok_or_else(|| format!("{registry} has no copy here yet. Refresh it first"))?;
    let (entry, top) = lookup(&copy, kind, entry_name)?;
    let plugin = plugin(&copy, entry_name);
    let source = Source::resolve(&shop, &entry, &plugin["source"])?;
    let row = source.row(&copy, &shop, entry_name)?;
    let old = items::installed(&stack, top, name);
    if let Some((old_kind, previous)) = update {
        if old.as_deref() != Some(old_kind) {
            return Err("the installed item changed".into());
        }
        if old_kind == top && (previous == &row || (!row.tree.is_empty() && previous.tree == row.tree)) {
            return Ok(json!({"ok":true,"changed":false}));
        }
    }
    if let Some(old) = &old
        && !replace
    {
        let pages = [
            lock::read(&stack)?.get(&format!("{old}/{name}")).and_then(|prior| installed_page(old, prior)),
            page(&source.url, &source.folder, &source.commit),
        ];
        return items::clash(&stack, old, top, name, &row, &entry.description, pages);
    }
    if top != SKILLS && top != "roles" {
        let have = plugin_names(MARKETPLACES[0])?;
        if let Some(missing) = strings(&plugin["dependencies"]).iter().find(|n| !have.contains(n)) {
            return Err(format!("{name} needs the plugin {missing}. Add {missing} first"));
        }
    }
    let from = source.materialize(&copy)?;
    let markets = marketplaces(&copy, top, name, entry_name, &plugin);
    let incoming = backup::Item { kind: top.into(), row: Some(row), markets };
    backup::change(&stack, name, old.as_deref(), incoming, false, |to| source.put(&from, to))?;
    Ok(json!({"ok":true}))
}

pub fn pick(registry: &str, kind: Kind, name: &str) -> Result<(), String> {
    let result = install(registry, kind.text(), name, false, None)?;
    if result["clash"].is_object() {
        return Err(format!("{name} is already in the stack"));
    }
    Ok(())
}
