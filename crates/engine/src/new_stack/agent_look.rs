use super::from_mac::skills::{self, Folder};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use whystack_providers::plugins::{ComputerSkill, ComputerSkills, computer_skills, found_agents};
use whystack_providers::usage::skill_loads::{AgentLoads, DAYS, has_logs, loads_by_agent};
use whystack_stack::find_stack::home;

type Agent = (&'static str, &'static str, ComputerSkills);

fn in_plugin(key: &Path, plugin: &str, skill: &str) -> bool {
    let parts: Vec<_> = key.iter().rev().take(4).collect();
    matches!(parts[..], [name, folder, _, tool] if name == skill && folder == "skills" && tool == plugin)
}

fn uses(skill: &ComputerSkill, loads: &HashMap<String, u64>) -> u64 {
    let real = fs::canonicalize(&skill.path).unwrap_or_else(|_| skill.path.clone());
    let hit = |key: &str| {
        let path = Path::new(key);
        match &skill.plugin {
            _ if path == real || path == skill.path => true,
            None => key == skill.name,
            Some(plugin) => key == format!("{plugin}:{}", skill.name) || in_plugin(path, plugin, &skill.name),
        }
    };
    loads.iter().filter(|(key, _)| hit(key)).map(|(_, n)| n).sum()
}

fn other_copies(agents: &[Agent]) -> BTreeMap<(&str, &str), Vec<&'static str>> {
    let mut places: BTreeMap<&str, Vec<(&Agent, PathBuf)>> = BTreeMap::new();
    for agent in agents {
        for skill in agent.2.skills.iter().filter(|s| s.plugin.is_none()) {
            let real = fs::canonicalize(&skill.path).unwrap_or_else(|_| skill.path.clone());
            places.entry(&skill.name).or_default().push((agent, real));
        }
    }
    let mut out = BTreeMap::new();
    for (name, list) in places {
        let folders: BTreeSet<&PathBuf> = list.iter().map(|(_, path)| path).collect();
        if folders.len() < 2 {
            continue;
        }
        let read: BTreeMap<&PathBuf, Folder> =
            folders.into_iter().filter_map(|path| Some((path, skills::read(path).ok()?))).collect();
        for (agent, path) in &list {
            let Some(mine) = read.get(path) else { continue };
            let differs = |other: &PathBuf| read.get(other).is_some_and(|theirs| !theirs.same(mine));
            let others: Vec<_> = list.iter().filter(|(_, other)| differs(other)).map(|(a, _)| a.1).collect();
            if !others.is_empty() {
                out.insert((agent.0, name), others);
            }
        }
    }
    out
}

fn card(agent: &Agent, copies: &BTreeMap<(&str, &str), Vec<&'static str>>, loads: Option<&AgentLoads>) -> Value {
    let (id, name, found) = agent;
    let mut rows: Vec<Value> = found
        .skills
        .iter()
        .map(|skill| {
            let others = skill.plugin.is_none().then(|| copies.get(&(*id, skill.name.as_str()))).flatten();
            json!({
                "name": skill.name,
                "plugin": skill.plugin,
                "uses": loads.map(|l| uses(skill, &l.skills)),
                "others": others.cloned().unwrap_or_default(),
            })
        })
        .collect();
    rows.sort_by_key(|row| (row["uses"].as_u64(), row["name"].to_string()));
    let plugins: BTreeSet<_> = found.skills.iter().filter_map(|s| s.plugin.as_ref()).collect();
    json!({
        "id": id,
        "name": name,
        "skills": rows,
        "plugins": plugins.len(),
        "pluginsRead": found.plugins_read,
        "logs": has_logs(id),
        "sessions": loads.map(|l| l.sessions),
    })
}

fn look(home: &Path, count: bool) -> Value {
    let known = found_agents();
    let ids: Vec<&str> = known.iter().map(|a| a.id).collect();
    let (agents, loads) = thread::scope(|scope| {
        let loads = scope.spawn(|| count.then(|| loads_by_agent(home, &ids)));
        let reads: Vec<_> = known.iter().map(|a| (a, scope.spawn(|| computer_skills(a.id, home, count)))).collect();
        let agents: Vec<Agent> =
            reads.into_iter().filter_map(|(a, read)| Some((a.id, a.name, read.join().ok()?))).collect();
        (agents, loads.join().ok().flatten())
    });
    let copies = other_copies(&agents);
    let none = AgentLoads::default();
    let mut cards: Vec<Value> = agents
        .iter()
        .map(|agent| {
            let loads = loads.as_ref().filter(|_| has_logs(agent.0)).map(|all| all.get(agent.0).unwrap_or(&none));
            card(agent, &copies, loads)
        })
        .collect();
    cards.sort_by_key(|card| std::cmp::Reverse(card["skills"].as_array().map_or(0, Vec::len)));
    json!({ "days": DAYS, "counted": count, "agents": cards })
}

pub fn look_json(count: bool) -> Result<String, String> {
    Ok(look(&home().ok_or("cannot find your home folder")?, count).to_string())
}

#[cfg(test)]
mod tests;
