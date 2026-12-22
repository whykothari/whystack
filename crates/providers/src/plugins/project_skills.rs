use super::*;
use crate::agents::connected_agents::{name_of, usable};
use crate::usage::plan_limits::ask_in;
use std::collections::{BTreeMap, BTreeSet};
use std::thread;

const READERS: [&str; 2] = ["claude", "codex"];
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

type Loaded = (Source, String);

pub struct Places {
    pub home: PathBuf,
    pub dir: PathBuf,
    pub core: HashSet<PathBuf>,
}

fn real(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

impl Places {
    fn source(&self, skill: &Path) -> Source {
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

fn skills_in(dir: &Path) -> Vec<(String, PathBuf)> {
    dirs(dir).into_iter().filter(|(_, d)| d.join("SKILL.md").is_file()).collect()
}

fn up_to_repo_root(dir: &Path) -> Vec<&Path> {
    let Some(root) = dir.ancestors().find(|d| d.join(".git").exists()) else {
        return vec![dir];
    };
    dir.ancestors().take_while(|d| d.starts_with(root)).collect()
}

fn plugin_skills(folder: &Path) -> BTreeSet<String> {
    let mut found: BTreeSet<String> = skills_in(&folder.join("skills")).into_iter().map(|(name, _)| name).collect();
    let more = &read_json(&folder.join(".claude-plugin/plugin.json"))["skills"];
    let paths = more.as_array().map_or_else(|| vec![more], |list| list.iter().collect());
    for path in paths.into_iter().filter_map(Value::as_str) {
        let path = folder.join(path);
        if path.join("SKILL.md").is_file() {
            found.extend(real(&path).file_name().map(|n| n.to_string_lossy().into_owned()));
        } else {
            found.extend(skills_in(&path).into_iter().map(|(name, _)| name));
        }
    }
    found
}

pub fn claude_skills(places: &Places, plugins: &Value) -> Vec<Loaded> {
    let mut overrides = Map::new();
    for file in [
        claude_home(&places.home).join("settings.json"),
        places.dir.join(".claude/settings.json"),
        places.dir.join(".claude/settings.local.json"),
    ] {
        overrides.extend(read_json(&file)["skillOverrides"].as_object().cloned().unwrap_or_default());
    }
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
    let mut found: Vec<Loaded> = folders
        .into_iter()
        .filter(|(name, _)| overrides.get(name) != Some(&json!("off")))
        .map(|(name, folder)| (places.source(&folder), name))
        .collect();
    for plugin in plugins.as_array().into_iter().flatten().filter(|p| p["enabled"] == true) {
        let Some(id) = plugin["id"].as_str() else { continue };
        let folder = [&plugin["readFromFolder"], &plugin["installPath"]]
            .into_iter()
            .filter_map(Value::as_str)
            .find(|path| !path.is_empty())
            .map(PathBuf::from);
        for name in folder.iter().flat_map(|f| plugin_skills(f)) {
            found.push((Source::Plugin(id.to_string()), name));
        }
    }
    found
}

pub fn codex_skills(places: &Places, reply: &Value) -> Vec<Loaded> {
    reply["result"]["data"]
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
                return Some((Source::Plugin(id.to_string()), name.to_string()));
            }
            let source = if skill["scope"] == "system" { Source::BuiltIn } else { places.source(path) };
            Some((source, name.to_string()))
        })
        .collect()
}

pub fn groups(read: &[(&str, Vec<Loaded>)]) -> Vec<Value> {
    let mut agents_of: BTreeMap<&Loaded, BTreeSet<&str>> = BTreeMap::new();
    for (agent, skills) in read {
        for skill in skills {
            agents_of.entry(skill).or_default().insert(agent);
        }
    }
    let mut groups: BTreeMap<(&Source, BTreeSet<&str>), Vec<&str>> = BTreeMap::new();
    for ((source, name), agents) in agents_of {
        groups.entry((source, agents)).or_default().push(name);
    }
    groups
        .into_iter()
        .map(|((source, agents), skills)| {
            let (kind, plugin) = match source {
                Source::Core => ("core", None),
                Source::Project => ("project", None),
                Source::Computer => ("computer", None),
                Source::Account => ("account", None),
                Source::Plugin(id) => ("plugin", Some(id)),
                Source::BuiltIn => ("built-in", None),
            };
            json!({ "kind": kind, "plugin": plugin, "agents": agents, "skills": skills })
        })
        .collect()
}

fn read(agent: &str, places: &Places) -> Result<Vec<Loaded>, String> {
    let bin = crate::agents::bin_of(agent).ok_or("cannot find its CLI on this computer")?;
    if agent == "claude" {
        let mut command = Spec::new(bin);
        command.current_dir(&places.dir).args(["plugin", "list", "--json"]);
        let (ok, text) = crate::agents::run_capped(&mut command, READ_LIMIT)?;
        let plugins = serde_json::from_str(&text).ok().filter(|_| ok).ok_or("cannot read its plugin list")?;
        return Ok(claude_skills(places, &plugins));
    }
    let reply = ask_in(
        Some(&places.dir),
        &bin,
        &["app-server"],
        &[
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize",
                    "params": { "clientInfo": { "name": "whystack-ui", "version": env!("CARGO_PKG_VERSION") } } }),
            json!({ "jsonrpc": "2.0", "method": "initialized" }),
            json!({ "jsonrpc": "2.0", "id": 2, "method": "skills/list", "params": { "cwds": [places.dir] } }),
        ],
        |v| v["id"] == 2,
    )?;
    match reply["error"]["message"].as_str() {
        Some(error) => Err(error.to_string()),
        None => Ok(codex_skills(places, &reply)),
    }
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
    for (agent, result) in results {
        let mut info = json!({ "name": name_of(agent) });
        match result {
            Ok(skills) => {
                info["count"] = json!(skills.iter().collect::<BTreeSet<_>>().len());
                loaded.push((agent, skills));
            }
            Err(error) => info["error"] = json!(error),
        }
        agents.insert(agent.to_string(), info);
    }
    Ok(json!({ "agents": agents, "groups": groups(&loaded) }).to_string())
}
