use super::*;
use crate::utils::run_context::Agents;
use whystack_providers::agents::{AGENTS, adapters::acts, connected_agents::name_of};
use whystack_providers::plugins::{real, up_to_repo_root};

const LINKS: [(&str, &str); 3] =
    [("copilot", ".github/skills"), ("cursor", ".cursor/skills"), ("grok", ".grok/skills")];

pub fn sessions(agents: &Agents) -> Vec<Value> {
    AGENTS
        .iter()
        .filter(|a| agents.on(a.id))
        .map(|a| {
            json!({"name":a.name,"command":a.bins.first(),"trust":match a.id {
                "grok" => Some("Trust this folder in Grok Build so it can read the project files."),
                "pi" => Some("Trust this folder in Pi so it can read the project files."),
                "copilot" => Some("GitHub Copilot CLI asks you to trust this folder."),
                _ => None,
            }})
        })
        .collect()
}

pub fn session_notes(ctx: &mut Ctx, agents: &Agents) {
    let sessions = sessions(agents);
    let names: Vec<_> = sessions.iter().filter_map(|a| a["name"].as_str()).collect();
    if names.is_empty() {
        ctx.say("No agents are connected. Connect one on the Providers page, then pick the mode again.");
        return;
    }
    ctx.say(format!("Start a new session in {}.", names.join(", ")));
    for note in sessions.iter().filter_map(|a| a["trust"].as_str()) {
        ctx.say(note);
    }
}

pub fn owner(id: &str) -> &str {
    if id == "vscode" { "copilot" } else { id }
}

pub fn folder(id: &str) -> Option<&'static str> {
    LINKS.iter().find(|(agent, _)| *agent == owner(id)).map(|(_, dir)| *dir)
}

fn folders(id: &str, dir: &Path, home: &Path) -> Vec<PathBuf> {
    let mut project = vec![".agents/skills"];
    if let Some(folder) = folder(id) {
        project.insert(0, folder);
    }
    match id {
        "cursor" => project.extend([".claude/skills", ".codex/skills"]),
        "grok" => project.extend([".claude/skills", ".cursor/skills"]),
        "copilot" => project.push(".claude/skills"),
        "opencode" => project.extend([".opencode/skills", ".claude/skills"]),
        _ => {}
    }
    let mut paths = Vec::new();
    for root in up_to_repo_root(dir) {
        paths.extend(project.iter().map(|p| root.join(p)));
    }
    paths.extend(acts(id).home_setup().skills.unwrap_or_default().iter().map(|p| home.join(p)));
    if id == "grok" {
        paths.extend([home.join(".claude/skills"), home.join(".cursor/skills")]);
    }
    if id == "antigravity" {
        paths.push(home.join(".agents/skills"));
    }
    paths
}

fn unlinking(ctx: &Ctx, dir: &Path) -> bool {
    ctx.acts.iter().any(|a| matches!(a, Act::Unlink { path } if path == dir))
}

fn same(ctx: &Ctx, dir: &Path, text: &str) -> bool {
    !unlinking(ctx, dir) && fs::read_to_string(dir.join("SKILL.md")).is_ok_and(|s| s == text)
}

fn listed(ctx: &Ctx, file: &Path, entry: &Value, name: &str, text: &str) -> bool {
    let Some(path) = entry.as_str().or_else(|| entry["path"].as_str()) else { return false };
    if strings(&entry["exclude"]).iter().any(|n| n == name) {
        return false;
    }
    let root = file.parent().unwrap();
    let base = if entry.is_object() { root.parent().unwrap_or(root) } else { root };
    let path = path.strip_prefix("~/").map_or_else(|| base.join(path), |p| ctx.env.home.join(p));
    (path.file_name().is_some_and(|n| n == name) && same(ctx, &path, text)) || same(ctx, &path.join(name), text)
}

pub fn apply(ctx: &mut Ctx, job: &ModeJob, row: &mut ProjectMode, id: &str) -> Result<(), String> {
    if job.skills.is_empty() || id == "copilot" && !job.agents.on(id) || id == "vscode" && job.agents.on("copilot") {
        return Ok(());
    }
    let id = owner(id);
    let folders = folders(id, job.dir, &ctx.env.home);
    let mut needed = Vec::new();
    for (name, skill) in job.skills {
        if !folders.iter().any(|f| same(ctx, &f.join(name), &skill.text)) {
            needed.push((name, skill));
        }
    }
    if needed.is_empty() {
        return Ok(());
    }
    let mut skills = Vec::new();
    if let Some(folder) = folder(id) {
        let mut links = json!({});
        for (name, skill) in needed {
            let dst = job.dir.join(folder).join(name);
            whystack_projects::files::no_links_between(job.dir, &dst)?;
            if !absent(&dst) && !unlinking(ctx, &dst) {
                ctx.say(format!("warning: {} keeps its own {name} because {} exists", name_of(id), short(&dst)));
                continue;
            }
            ctx.view.check_write(&dst)?;
            let src = real(&skill.dir);
            links[name] = json!(src);
            ctx.act(Act::Link { src, dst });
            skills.push(name);
        }
        if !skills.is_empty() {
            row.set(id, "links", links);
            row.set(id, "linkDepth", project_lists::depth(ctx, job.dir, &job.dir.join(folder).join("skill")));
        }
    } else {
        let (key, record, file) = match id {
            "antigravity" => ("entries", "antigravity.skills", project_lists::extra("antigravity.skills")),
            "pi" => ("skills", "pi.skills", project_lists::extra("pi.skills")),
            "opencode" => ("skills", id, OpenCode.settings().unwrap()),
            _ => return Ok(()),
        };
        let path = file.checked_path(job.dir)?;
        let have = ctx.read_json(&path)?.unwrap_or_default();
        let mut entries = Vec::new();
        for (name, skill) in needed {
            if have[key].as_array().into_iter().flatten().any(|e| listed(ctx, &path, e, name, &skill.text)) {
                continue;
            }
            if key == "entries" && strings(&have["exclude"]).contains(name) {
                ctx.say(format!("warning: Antigravity skips {name} because the project excludes it"));
                continue;
            }
            let src = real(&skill.dir);
            let shown = src.strip_prefix(&ctx.env.home).map(|p| Path::new("~").join(p)).unwrap_or(src);
            entries.push(if key == "entries" { json!({"path":shown}) } else { json!(shown) });
            skills.push(name);
        }
        project_lists::append(ctx, row, record, &file, key, entries)?;
    }
    if !skills.is_empty() {
        row.set(id, "skills", json!(skills));
    }
    Ok(())
}

pub fn links<'a>(dir: &'a Path, row: &'a ProjectMode) -> impl Iterator<Item = (PathBuf, &'a Path, usize)> {
    LINKS.into_iter().flat_map(move |(id, folder)| {
        let depth = row.agent(id)["linkDepth"].as_u64().unwrap_or(0).min(2) as usize;
        row.agent(id)["links"].as_object().into_iter().flatten().filter_map(move |(name, target)| {
            let path = Path::new(name);
            (path.file_name()? == path.as_os_str()).then_some((
                dir.join(folder).join(name),
                Path::new(target.as_str()?),
                depth,
            ))
        })
    })
}

pub fn unuse(ctx: &mut Ctx, dir: &Path, row: &ProjectMode) -> Result<(), String> {
    for (path, target, depth) in links(dir, row) {
        whystack_projects::files::no_links_between(dir, &path)?;
        if fs::read_link(&path).is_ok_and(|p| p == target) {
            ctx.act(Act::Unlink { path: path.clone() });
            prune_dirs(ctx, &path, depth);
        } else if !absent(&path) {
            ctx.say(format!("keeps {} because the link changed", short(&path)));
        }
    }
    Ok(())
}
