use super::adapters::marketplaces::MARKETPLACES;
use super::git_copy::{copy_of, record_of};
use super::read_entries::{Kind, entries, json_in, market, source_folder, stack_shaped};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use whystack_base::json_paths::pretty;
use whystack_base::run_program::{self, Spec};
use whystack_base::toml_text::quote;
use whystack_stack::find_stack::root;
use whystack_stack::mcp_servers::{MCP_SCHEMA, server_ok};
use whystack_stack::plugins::{all_or_nothing, append_plugin, plugin_name_free, plugin_names};
use whystack_stack::registry::{Added, MCP, SKILLS};
use whystack_stack::roles::mode_name_free;
use whystack_stack::stack_files::{check_name, make_dir, no_links, save, stack_lock, strings};

const SOURCE: &str = "SOURCE.toml";
const MAX_FILES: usize = 2000;

fn copy_folder(from: &Path, to: &Path, left: &mut usize) -> Result<(), String> {
    make_dir(to)?;
    let read = |e: std::io::Error| format!("cannot read {}: {e}", from.display());
    for entry in fs::read_dir(from).map_err(read)?.flatten() {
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

fn note_source(row: &Added, folder: &str, to: &Path) -> Result<(), String> {
    let file = to.join(SOURCE);
    let old: toml::Table = fs::read_to_string(&file).ok().and_then(|t| toml::from_str(&t).ok()).unwrap_or_default();
    if old.contains_key("commit") {
        return Ok(());
    }
    let commit = record_of(row).commit.unwrap_or_default();
    let repo = row.url.trim_start_matches("https://github.com/").trim_end_matches(".git");
    let day = run_program::run_ok(Spec::new("date").arg("+%Y-%m-%d")).unwrap_or_default();
    let mut text = format!(
        "source = {}\ncommit = {}\npinned = {}\n",
        quote(&format!("{repo}/{folder}")),
        quote(&commit),
        day.trim()
    );
    for key in ["license", "author"] {
        if let Some(value) = old.get(key).and_then(toml::Value::as_str) {
            text.push_str(&format!("{key} = {}\n", quote(value)));
        }
    }
    save(&file, SOURCE, &text)
}

fn copy_new(row: &Added, copy: &Path, folder: &str, to: &Path) -> Result<(), String> {
    no_links(to)?;
    if to.exists() {
        return Err(format!("{} is already in the stack", whystack_stack::stack_files::in_repo(to)));
    }
    let mut left = MAX_FILES;
    let done = copy_folder(&copy.join(folder), to, &mut left).and_then(|()| note_source(row, folder, to));
    if done.is_err() {
        let _ = fs::remove_dir_all(to);
    }
    done
}

fn market_entry(copy: &Path, file: &str, name: &str) -> Option<String> {
    let market = json_in(copy, file);
    let entry = market["plugins"].as_array()?.iter().find(|p| p["name"] == name)?;
    Some(pretty(entry).trim_end().lines().map(|l| format!("    {l}")).collect::<Vec<_>>().join("\n"))
}

fn copy_plugin(row: &Added, copy: &Path, stack: &Path, name: &str) -> Result<(), String> {
    let market = market(copy);
    let plugin = market["plugins"].as_array().into_iter().flatten().find(|p| p["name"] == name);
    let plugin = plugin.ok_or("the registry does not list this plugin")?;
    let folder = source_folder(plugin).ok_or("the registry does not hold the files of this plugin")?;
    plugin_name_free(name)?;
    mode_name_free(name)?;
    let have = plugin_names(MARKETPLACES[0])?;
    if let Some(missing) = strings(&plugin["dependencies"]).iter().find(|n| !have.contains(n)) {
        return Err(format!("{name} needs the plugin {missing}. Add {missing} first"));
    }
    let to = stack.join(&folder);
    if to.exists() {
        return Err(format!("{folder} is already in the stack"));
    }
    all_or_nothing(&to, name, || {
        copy_new(row, copy, &folder, &to)?;
        for file in MARKETPLACES {
            if let Some(entry) = market_entry(copy, file, name) {
                append_plugin(file, &entry)?;
            }
        }
        Ok(())
    })
}

fn copy_server(copy: &Path, stack: &Path, name: &str) -> Result<(), String> {
    let path = format!("{MCP}/{name}.json");
    let to = stack.join(&path);
    if to.exists() {
        return Err(format!("{path} is already in the stack"));
    }
    let server: Value = json_in(copy, &path)["mcpServers"][name].clone();
    if !server_ok(name, &server) {
        return Err(format!("{name} breaks the MCP rules of whystack check, so whystack does not copy it"));
    }
    make_dir(&stack.join(MCP))?;
    let file = json!({ "$schema": MCP_SCHEMA, "mcpServers": { name: server } });
    save(&to, &path, &format!("{}\n", pretty(&file).trim_end()))
}

pub fn pick(registry: &str, kind: Kind, name: &str) -> Result<(), String> {
    check_name(name)?;
    let row = super::find(registry)?;
    let copy = copy_of(&row).ok_or_else(|| format!("{registry} has no copy here yet. Refresh it first"))?;
    let list = entries(&copy);
    let entry = list
        .iter()
        .find(|e| e.kind == kind && e.name == name && e.from.is_none())
        .ok_or_else(|| format!("{registry} has no {} named {name}", kind.text()))?;
    if kind == Kind::Plugin && !stack_shaped(&copy) {
        return Err(format!("{name}@{registry} stays in its marketplace. Add it to a role on the Roles page"));
    }
    let _lock = stack_lock()?;
    let stack = root()?;
    match kind {
        Kind::Plugin => copy_plugin(&row, &copy, &stack, name),
        Kind::Skill => {
            let folder = entry.folder.as_deref().unwrap_or_default();
            copy_new(&row, &copy, folder, &stack.join(SKILLS).join(name))
        }
        Kind::Mcp => copy_server(&copy, &stack, name),
    }
}
