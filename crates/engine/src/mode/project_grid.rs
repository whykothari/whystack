use super::*;
use std::collections::BTreeSet;
use whystack_base::encryption;
use whystack_projects::workspace;
use whystack_providers::agents::{AGENTS, Agent, connected_agents};
use whystack_stack::repo;

fn differs(row: &ProjectMode) -> bool {
    if adapters::project_skills::links(&row.dir, row)
        .any(|(path, target, _)| fs::read_link(path).ok().as_deref() != Some(target))
    {
        return true;
    }
    stop_mode::owned_files(row).into_iter().any(|(file, old)| {
        let entries = old.as_array().into_iter().flatten();
        let mut recorded = entries
            .filter_map(|entry| {
                let wrote = entry.get("wrote").or_else(|| entry.get("added"))?;
                (!encryption::is_sealed(wrote)).then_some((entry, wrote))
            })
            .peekable();
        if recorded.peek().is_none() {
            return false;
        }
        let path = row.dir.join(file.rel);
        let Some(now) = fs::read_to_string(&path).ok().and_then(|text| config_text::parse(&path, &text)) else {
            return true;
        };
        recorded.any(|(entry, wrote)| {
            let current = json_paths::get(&now, &json_paths::path_of(entry));
            if let Some(added) = entry.get("added").and_then(Value::as_array) {
                return !current.and_then(Value::as_array).is_some_and(|list| added.iter().all(|v| list.contains(v)));
            }
            current != Some(wrote)
        })
    })
}

fn card(dir: &Path, node: &Value, mode: Option<&ProjectMode>) -> Value {
    json!({
        "name": node["name"], "dir": short(dir), "exists": dir.is_dir(),
        "differs": mode.is_some_and(differs),
        "worktrees": node["worktrees"].as_array().map_or(0, Vec::len),
    })
}

pub(super) fn grid(
    saved: &[PathBuf],
    added: &[PathBuf],
    hidden: &[PathBuf],
    rows: Vec<ProjectMode>,
) -> Result<Value, String> {
    let modes: BTreeMap<_, _> =
        rows.into_iter().filter(ProjectMode::has_mode).map(|row| (row.dir.clone(), row)).collect();
    let mut seen: BTreeSet<_> = hidden.iter().cloned().collect();
    let mut workspaces = workspace::workspace_groups(saved, hidden);
    for group in &mut workspaces {
        for node in group["projects"].as_array_mut().into_iter().flatten() {
            let dir = workspace::expand(node["dir"].as_str().unwrap_or_default())?;
            *node = card(&dir, node, modes.get(&dir));
            seen.insert(dir);
        }
    }
    let mut other = Vec::new();
    for dir in added.iter().chain(modes.keys()) {
        let mode = modes.get(dir);
        if !seen.insert(dir.clone()) || mode.is_some_and(|m| m.worktree.is_some()) || repo::main_clone(dir).is_some() {
            continue;
        }
        other.push(card(dir, &project::project_node(dir), mode));
    }
    Ok(json!({"workspaces": workspaces, "other": other, "picker": cfg!(target_os = "macos")}))
}

pub fn grid_json() -> Result<String, String> {
    let rows = project_modes::store()?.as_ref().map(project_modes::all).transpose()?.unwrap_or_default();
    let mut grid = grid(&workspace::saved()?, &workspace::added()?, &workspace::hidden()?, rows)?;
    let (mut groups, mut other) = (grid["workspaces"].take(), grid["other"].take());
    let listed = groups.as_array_mut().into_iter().flatten().filter_map(|w| w["projects"].as_array_mut()).flatten();
    for card in listed.chain(other.as_array_mut().into_iter().flatten()) {
        let dir = workspace::expand(card["dir"].as_str().unwrap_or_default())?;
        card["facts"] = project::folder_facts::known_facts(&dir);
    }
    grid["workspaces"] = groups;
    grid["other"] = other;
    Ok(grid.to_string())
}

fn agent_row(dir: &Path, agent: &Agent, mode: Option<&ProjectMode>) -> Value {
    let mut paths = agent.project_files.to_vec();
    let owner = adapters::project_skills::owner(agent.id);
    paths.extend(adapters::project_skills::folder(agent.id));
    let mut extra = false;
    for (id, path) in adapters::project_lists::EXTRA {
        if id.split_once('.').is_some_and(|(prefix, _)| prefix == agent.id) {
            extra |= mode.is_some_and(|m| m.old(id).is_some());
            if !paths.contains(&path) {
                paths.push(path);
            }
        }
    }
    let files: Vec<_> = paths.iter().map(|path| json!({"path": path, "exists": dir.join(path).exists()})).collect();
    let adapter = adapters::all().iter().find(|w| w.id() == agent.id || w.project_ids().contains(&agent.id));
    let wrote = mode
        .filter(|m| m.has_mode())
        .is_some_and(|m| extra || !m.list(owner, "skills").is_empty() || adapter.is_some_and(|w| w.old(m).is_some()));
    let state = if wrote {
        "set"
    } else if files.iter().any(|file| file["exists"] == true) {
        "own"
    } else {
        "none"
    };
    let writer = adapter.is_some_and(|w| w.settings().is_some());
    let mut row = json!({"id": agent.id, "name": agent.name, "state": state, "writer": writer, "files": files});
    if let Some(w) = adapter.filter(|w| !w.project_ids().is_empty()) {
        row["skills"] = json!(mode.map(|m| m.list(owner, "skills")).unwrap_or_default());
        if let Some(m) = mode {
            row["note"] = m.agent(agent.id)["note"].clone();
            row["off"] = json!(adapters::minus(&m.list(agent.id, "off"), &m.list(agent.id, "skippedOff")));
            row["skippedOff"] = json!(m.list(agent.id, "skippedOff"));
        }
        row["servers"] = mode.and_then(|m| m.agent(w.id()).get("servers")).cloned().unwrap_or(json!([]));
    }
    row
}

pub(super) fn setup(dir: &Path, mode: Option<&ProjectMode>, state: &connected_agents::State) -> Value {
    let agents: Vec<_> = AGENTS.iter().filter(|a| state.usable(a.id)).map(|a| agent_row(dir, a, mode)).collect();
    let trees: Vec<_> =
        git_worktrees::worktrees_of(dir).iter().map(|tree| json!({"name": tree["name"], "dir": tree["dir"]})).collect();
    json!({
        "dir": short(dir), "name": project::file_name(dir), "mode": mode.and_then(|m|m.name.as_ref()), "picked": project::picked_mode(dir),
        "instructions": adapters::instructions(dir), "agents": agents, "worktrees": trees,
    })
}

pub fn setup_json(dir: &str) -> Result<String, String> {
    let dir = workspace::allowed(dir)?;
    let mode = project_modes::store()?.as_ref().map(|db| project_modes::load(db, &dir)).transpose()?.flatten();
    Ok(setup(&dir, mode.as_ref(), &connected_agents::load().unwrap_or_default()).to_string())
}
