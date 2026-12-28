use crate::device::own_plugin::MARKET;
use crate::registries::is_built_in;
use serde_json::Value;
use std::fs;
use std::path::Path;
use whystack_base::toml_text::quote;
use whystack_providers::agents::adapters::{claude::claude_settings, codex::codex_config};
use whystack_providers::plugins::set_line;
use whystack_stack::registry::{Added, git_address, registry_name_ok, with_registry};

pub struct Plugin {
    pub id: String,
    pub file: &'static str,
    pub why_left: Option<String>,
}

fn read(path: &Path) -> Value {
    fs::read_to_string(path).ok().and_then(|t| whystack_base::config_text::parse(path, &t)).unwrap_or_default()
}

fn address(source: &Value) -> Option<(String, Option<String>)> {
    let text = source["repo"].as_str().or_else(|| source["url"].as_str())?;
    let (url, at) = git_address(text).ok()?;
    Some((url, source["ref"].as_str().map(str::to_string).or(at)))
}

fn claude(home: &Path, stack_text: &mut String) -> Vec<Plugin> {
    let settings = read(&claude_settings(home));
    let known = read(&home.join(".claude/plugins/known_marketplaces.json"));
    let mut out = Vec::new();
    let mut added = Vec::new();
    for (id, on) in settings["enabledPlugins"].as_object().into_iter().flatten() {
        let (Some((_, market)), Some(on)) = (id.rsplit_once('@'), on.as_bool()) else { continue };
        if market == MARKET {
            continue;
        }
        let mut plugin = Plugin { id: id.clone(), file: "~/.claude/settings.json", why_left: None };
        if !is_built_in(market) && !added.contains(&market) {
            let lists = [&known, &settings["extraKnownMarketplaces"]];
            let source = lists.into_iter().find_map(|list| address(&list[market]["source"]));
            match source.filter(|_| registry_name_ok(market)) {
                Some((url, git_ref)) => {
                    let row = Added { name: market.into(), url, git_ref, marketplace: true };
                    *stack_text = with_registry(stack_text, &row);
                    added.push(market);
                }
                None => plugin.why_left = Some("Its marketplace has no git address.".into()),
            }
        }
        if plugin.why_left.is_none() {
            *stack_text = set_line(stack_text, "claude.enabledPlugins", &quote(id), Some(&on.to_string()));
        }
        out.push(plugin);
    }
    out
}

fn codex(home: &Path, stack_text: &mut String) -> Vec<Plugin> {
    let config = read(&codex_config(home));
    let mut out = Vec::new();
    for (id, table) in config["plugins"].as_object().into_iter().flatten() {
        let (Some((_, market)), Some(on)) = (id.rsplit_once('@'), table["enabled"].as_bool()) else { continue };
        if market == MARKET {
            continue;
        }
        let table = format!("codex.plugins.{}", quote(id));
        *stack_text = set_line(stack_text, &table, "enabled", Some(&on.to_string()));
        out.push(Plugin { id: id.clone(), file: "~/.codex/config.toml", why_left: None });
    }
    out
}

pub fn record(agent: &str, home: &Path, stack_text: &mut String) -> Vec<Plugin> {
    match agent {
        "claude" => claude(home, stack_text),
        "codex" => codex(home, stack_text),
        _ => Vec::new(),
    }
}

pub fn subagents(agent: &str, home: &Path) -> Vec<String> {
    let dir = match agent {
        "claude" => ".claude/agents",
        "codex" => ".codex/agents",
        "cursor" => ".cursor/agents",
        "copilot" => ".copilot/agents",
        "opencode" => ".config/opencode/agents",
        _ => return Vec::new(),
    };
    let files = fs::read_dir(home.join(dir)).into_iter().flatten().flatten().map(|e| e.path());
    let mut names: Vec<String> = files
        .filter(|path| path.is_file())
        .filter_map(|path| Some(path.file_stem()?.to_string_lossy().into_owned()))
        .filter(|name| !name.starts_with('.'))
        .collect();
    names.sort();
    names
}
