use super::*;
use crate::agents::connected_agents::{name_of, usable};
use crate::usage::plan_limits::codex_ask;
use std::collections::{BTreeMap, BTreeSet};
use std::thread;
use std::time::UNIX_EPOCH;
use whystack_stack::repo::{MAX_TEXT, to_text, walk};
use whystack_stack::text_checks::frontmatter;

const READERS: [&str; 9] = ALL_AGENTS;
const MAX_FILES: usize = 200;
const READ_LIMIT: Duration = Duration::from_secs(20);

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Source {
    Core,
    Project,
    Computer,
    Account,
    Plugin(String),
    BuiltIn,
}

pub struct Skill {
    pub(super) source: Source,
    pub(super) name: String,
    pub(super) path: PathBuf,
    pub(super) on: bool,
}

#[derive(Default)]
pub struct Read {
    pub skills: Vec<Skill>,
    pub plugins: Vec<(String, bool)>,
}

pub struct Places {
    pub home: PathBuf,
    pub dir: PathBuf,
    pub core: HashSet<PathBuf>,
}

pub fn real(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

impl Places {
    pub(super) fn source(&self, skill: &Path) -> Source {
        if self.core.contains(&real(skill)) {
            Source::Core
        } else if skill.components().any(|c| c.as_os_str() == "synced") {
            Source::Account
        } else if skill.starts_with(&self.dir) || skill.starts_with(real(&self.dir)) {
            Source::Project
        } else {
            Source::Computer
        }
    }
}

pub fn skills_in(dir: &Path) -> Vec<(String, PathBuf)> {
    dirs(dir).into_iter().filter(|(_, d)| d.join("SKILL.md").is_file()).collect()
}

pub fn up_to_repo_root(dir: &Path) -> Vec<&Path> {
    let Some(root) = dir.ancestors().find(|d| d.join(".git").exists()) else {
        return vec![dir];
    };
    dir.ancestors().take_while(|d| d.starts_with(root)).collect()
}

pub fn plugin_skills(folder: &Path) -> BTreeMap<String, PathBuf> {
    let mut found: BTreeMap<String, PathBuf> = skills_in(&folder.join("skills")).into_iter().collect();
    let manifest = [
        "plugin.json",
        ".claude-plugin/plugin.json",
        ".antigravity-plugin/plugin.json",
        ".gemini-plugin/plugin.json",
        ".github/plugin/plugin.json",
    ]
    .iter()
    .map(|file| read_json(&folder.join(file)))
    .find(|v| !v["skills"].is_null())
    .unwrap_or_default();
    let more = &manifest["skills"];
    let paths = more.as_array().map_or_else(|| vec![more], |list| list.iter().collect());
    for path in paths.into_iter().filter_map(Value::as_str) {
        let path = folder.join(path);
        if path.join("SKILL.md").is_file() {
            let path = real(&path);
            found.extend(path.file_name().map(|n| (n.to_string_lossy().into_owned(), path.clone())));
        } else {
            found.extend(skills_in(&path));
        }
    }
    found
}

fn overrides(file: &Path) -> Map<String, Value> {
    read_json(file)["skillOverrides"].as_object().cloned().unwrap_or_default()
}

pub fn claude_skills(places: &Places, plugins: &Value) -> Read {
    let settings = claude_home(&places.home).join("settings.json");
    let everywhere = overrides(&settings);
    let mut here = everywhere.clone();
    for file in ["settings.json", "settings.local.json"] {
        here.extend(overrides(&places.dir.join(".claude").join(file)));
    }
    let off = json!("off");
    let user = claude_home(&places.home).join("skills");
    let mut folders = skills_in(&user);
    for dir in up_to_repo_root(&places.dir) {
        for (name, folder) in skills_in(&dir.join(".claude/skills")) {
            if !folders.iter().any(|(n, _)| *n == name) {
                folders.push((name, folder));
            }
        }
    }
    folders.extend(dirs(&user.join("synced")).into_iter().flat_map(|(_, account)| skills_in(&account)));
    let mut found: Vec<Skill> = folders
        .into_iter()
        .filter_map(|(name, path)| {
            let source = places.source(&path);
            let on = source == Source::Account || here.get(&name) != Some(&off);
            (on || everywhere.get(&name) != Some(&off)).then_some(Skill { source, name, path, on })
        })
        .collect();
    let enabled = &read_json(&settings)["enabledPlugins"];
    let mut listed: BTreeMap<String, bool> = BTreeMap::new();
    for plugin in plugins.as_array().into_iter().flatten() {
        let Some(id) = plugin["id"].as_str() else { continue };
        let on = plugin["enabled"] == true;
        let off_here = enabled[id] == true && project_value("claude", &places.home, &places.dir, id) == false;
        if (!on && !off_here) || listed.contains_key(id) {
            continue;
        }
        let folder = [&plugin["readFromFolder"], &plugin["installPath"]]
            .into_iter()
            .filter_map(Value::as_str)
            .find(|path| !path.is_empty())
            .map(PathBuf::from);
        let Some(folder) = folder else { continue };
        listed.insert(id.to_string(), on);
        for (name, path) in plugin_skills(&folder) {
            found.push(Skill { source: Source::Plugin(id.to_string()), name, path, on });
        }
    }
    Read { skills: found, plugins: listed.into_iter().collect() }
}

pub fn plugin_on(agent: &str, home: &Path, dir: &Path, id: &str) -> Result<bool, String> {
    if !matches!(agent, "claude" | "codex") {
        let list = loaded_plugins(agent, home, dir)?;
        return Ok(list.iter().any(|p| p.on && (p.id == id || p.id == tool_of(id))));
    }
    let everywhere = match agent {
        "claude" => read_json(&claude_home(home).join("settings.json"))["enabledPlugins"][id] == true,
        _ => read_toml(&codex_config(home))["plugins"][id]["enabled"] == true,
    };
    Ok(project_value(agent, home, dir, id).as_bool().unwrap_or(everywhere))
}

pub fn codex_plugin_folder(home: &Path, id: &str) -> Option<PathBuf> {
    let (name, market) = id.split_once('@')?;
    dirs(&home.join(".codex/plugins/cache").join(market).join(name)).pop().map(|(_, folder)| folder)
}

fn codex_plugins(places: &Places) -> Vec<(String, bool)> {
    let config = read_toml(&codex_config(&places.home));
    let trusted = codex_trusted(&places.home, &places.dir);
    let plugins = config["plugins"].as_object().into_iter().flatten();
    plugins
        .filter_map(|(id, table)| {
            let everywhere = table["enabled"] != false;
            let here = project_value("codex", &places.home, &places.dir, id).as_bool().filter(|_| trusted);
            let on = here.unwrap_or(everywhere);
            ((on || everywhere) && codex_plugin_folder(&places.home, id).is_some()).then(|| (id.clone(), on))
        })
        .collect()
}

pub fn codex_skills(places: &Places, reply: &Value) -> Read {
    let mut skills: Vec<Skill> = reply["result"]["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| entry["skills"].as_array())
        .flatten()
        .filter(|skill| skill["enabled"] != false)
        .filter_map(|skill| {
            let (name, path) = (skill["name"].as_str()?, Path::new(skill["path"].as_str()?).parent()?);
            if let Some((plugin, name)) = name.split_once(':') {
                let id = skill["pluginId"].as_str().unwrap_or(plugin);
                let source = Source::Plugin(id.to_string());
                return Some(Skill { source, name: name.to_string(), path: path.to_path_buf(), on: true });
            }
            let source = if skill["scope"] == "system" { Source::BuiltIn } else { places.source(path) };
            Some(Skill { source, name: name.to_string(), path: path.to_path_buf(), on: true })
        })
        .collect();
    let plugins = codex_plugins(places);
    for (id, _) in plugins.iter().filter(|(_, on)| !on) {
        for (name, path) in codex_plugin_folder(&places.home, id).iter().flat_map(|f| plugin_skills(f)) {
            skills.push(Skill { source: Source::Plugin(id.clone()), name, path, on: false });
        }
    }
    Read { skills, plugins }
}

struct Row<'a> {
    path: &'a Path,
    agents: BTreeSet<&'a str>,
    off: BTreeSet<&'a str>,
}

pub fn weigh(name: &str, folder: &Path, agents: &BTreeSet<&str>) -> Value {
    let tokens = |text: &str| (text.chars().count() + 2) / 4;
    let text = fs::read_to_string(folder.join("SKILL.md")).unwrap_or_default();
    let body = text.strip_prefix("---\n").and_then(|t| t.split_once("\n---\n")).map_or(text.as_str(), |(_, body)| body);
    let yaml = fs::read_to_string(folder.join("agents/openai.yaml")).unwrap_or_default();
    let manual = |agent: &str| match agent {
        "claude" | "copilot" | "vscode" | "pi" | "grok" | "cursor" | "antigravity" | "opencode" => {
            frontmatter(&text, "disable-model-invocation").trim() == "true"
        }
        _ => yaml
            .lines()
            .any(|l| l.trim().strip_prefix("allow_implicit_invocation:").is_some_and(|v| v.trim() == "false")),
    };
    let starts: BTreeMap<&str, &str> =
        agents.iter().map(|agent| (*agent, if manual(agent) { "call" } else { "auto" })).collect();
    let about = frontmatter(&text, "description");
    let about = about.trim().trim_matches(['"', '\'']);
    let always = if starts.values().any(|s| *s == "auto") { tokens(&format!("{name} {about}")) } else { 0 };
    json!({ "name": name, "about": about.replace("\\\"", "\""), "starts": starts, "always": always, "perUse": tokens(body) })
}

pub fn groups(read: &[(&str, Read)]) -> Vec<Value> {
    let mut groups: BTreeMap<&Source, BTreeMap<(&str, PathBuf), Row>> = BTreeMap::new();
    for (agent, read) in read {
        for Skill { source, name, path, on } in &read.skills {
            let row = groups
                .entry(source)
                .or_default()
                .entry((name, if matches!(source, Source::Plugin(_)) { PathBuf::new() } else { real(path) }));
            let row = row.or_insert(Row { path, agents: BTreeSet::new(), off: BTreeSet::new() });
            row.agents.insert(agent);
            if !on {
                row.off.insert(agent);
            }
        }
    }
    groups
        .into_iter()
        .map(|(source, skills)| {
            let skills: Vec<Value> = skills
                .into_iter()
                .map(|((name, _), row)| {
                    let mut skill = weigh(name, row.path, &row.agents);
                    skill["path"] = json!(real(row.path));
                    skill["agents"] = json!(row.agents);
                    skill["off"] = json!(row.off);
                    skill
                })
                .collect();
            let (kind, plugin) = match source {
                Source::Core => ("core", None),
                Source::Project => ("project", None),
                Source::Computer => ("computer", None),
                Source::Account => ("account", None),
                Source::Plugin(id) => ("plugin", Some(id)),
                Source::BuiltIn => ("built-in", None),
            };
            json!({ "kind": kind, "plugin": plugin, "skills": skills })
        })
        .collect()
}

fn read(agent: &str, places: &Places) -> Result<Read, String> {
    if !matches!(agent, "claude" | "codex") {
        let mut plugins = loaded_plugins(agent, &places.home, &places.dir)?;
        if let Ok(m) = market() {
            for plugin in &mut plugins {
                plugin.id = stack_id(&m, std::mem::take(&mut plugin.id));
            }
        }
        return Ok(native_skills(agent, places, plugins));
    }
    let bin = crate::agents::bin_of(agent).ok_or("cannot find its CLI on this computer")?;
    if agent == "claude" {
        let mut command = Spec::new(bin);
        command.current_dir(&places.dir).args(["plugin", "list", "--json"]);
        let (ok, text) = crate::agents::run_capped(&mut command, READ_LIMIT)?;
        let plugins = serde_json::from_str(&text).ok().filter(|_| ok).ok_or("cannot read its plugin list")?;
        return Ok(claude_skills(places, &plugins));
    }
    let reply = codex_ask(Some(&places.dir), &bin, "skills/list", json!({ "cwds": [places.dir] }))?;
    Ok(codex_skills(places, &reply))
}

pub fn project_skills_json(dir: &str) -> Result<String, String> {
    let home = home().ok_or("cannot find your home folder")?;
    let dir = resolve(dir)?.ok_or("dir is missing")?;
    let core = whystack_stack::registry::skill_dirs(&root()?, "core").iter().map(|d| real(d)).collect();
    let places = Places { home, dir, core };
    let results: Vec<_> = thread::scope(|scope| {
        let reads: Vec<_> = READERS
            .into_iter()
            .filter(|agent| usable(agent))
            .map(|agent| (agent, scope.spawn(|| read(agent, &places))))
            .collect();
        reads.into_iter().map(|(a, r)| (a, r.join().unwrap_or_else(|_| Err("the read stopped".into())))).collect()
    });
    let mut agents = Map::new();
    let mut loaded = Vec::new();
    let mut plugins: BTreeMap<String, BTreeMap<&str, bool>> = BTreeMap::new();
    for (agent, result) in results {
        let mut info = json!({ "name": name_of(agent), "trusted": trusts_project(agent, &places.home, &places.dir), "skillNote": skill_note(agent) });
        match result {
            Ok(read) => {
                for (id, on) in &read.plugins {
                    plugins.entry(id.clone()).or_default().insert(agent, *on);
                }
                loaded.push((agent, read));
            }
            Err(error) => info["error"] = json!(error),
        }
        agents.insert(agent.to_string(), info);
    }
    Ok(json!({ "home": places.home, "dir": real(&places.dir), "agents": agents, "plugins": plugins, "groups": groups(&loaded) }).to_string())
}

pub fn project_skill_json(path: &str) -> Result<String, String> {
    let folder = real(Path::new(path));
    if !folder.join("SKILL.md").is_file() {
        return Err("this folder has no SKILL.md".into());
    }
    let mut names = Vec::new();
    walk(&folder, &folder, &mut names);
    names.sort();
    names.truncate(MAX_FILES);
    let files: Vec<Value> = names
        .into_iter()
        .map(|name| {
            let file = folder.join(&name);
            let info = file.metadata().ok();
            let time = info.as_ref().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(UNIX_EPOCH).ok());
            let small = info.is_some_and(|m| m.len() <= MAX_TEXT as u64);
            let text = small.then(|| fs::read(&file).ok().and_then(to_text)).flatten();
            json!({ "name": name, "text": text, "time": time.map_or(0, |t| t.as_secs()) })
        })
        .collect();
    Ok(json!({ "files": files }).to_string())
}
