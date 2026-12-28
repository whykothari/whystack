use super::*;
use whystack_projects::files::looks_secret;
use whystack_stack::text_checks::frontmatter;

pub struct Items {
    pub rows: Vec<Value>,
    read: Vec<String>,
}

impl Items {
    pub fn count(&self, agent: &str) -> Value {
        if !self.read.iter().any(|id| id == agent) {
            return Value::Null;
        }
        json!(self.rows.iter().filter(|row| row["agents"][agent] == "on").count())
    }
}

fn state(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

fn claude_plugins(home: &Path) -> Vec<(String, bool)> {
    let installed = read_json(&claude_home(home).join("plugins/installed_plugins.json"));
    let every = read_json(&claude_home(home).join("settings.json"));
    let user = |list: &Value| list.as_array().into_iter().flatten().any(|i| i["scope"] == "user");
    installed["plugins"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, list)| user(list))
        .map(|(id, _)| (id.clone(), every["enabledPlugins"][id] != false))
        .collect()
}

fn codex_plugins(home: &Path) -> Vec<(String, bool)> {
    let config = read_toml(&codex_config(home));
    let cache = codex_config(home).with_file_name("plugins").join("cache");
    config["plugins"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(id, _)| id.split_once('@').is_some_and(|(name, market)| cache.join(market).join(name).is_dir()))
        .map(|(id, table)| (id.clone(), table["enabled"] != false))
        .collect()
}

fn agent_plugins(agent: &str, home: &Path) -> Option<Vec<(String, bool)>> {
    match agent {
        "claude" => Some(claude_plugins(home)),
        "codex" => Some(codex_plugins(home)),
        "grok" => Some(crate::plugins::grok_plugins(home, None).into_iter().map(|p| (p.id, p.on)).collect()),
        "antigravity" | "copilot" | "vscode" => {
            connected_agents::usable(agent).then(|| listed_plugins(agent)).flatten()
        }
        _ => {
            let dir = local_plugins(agent, home)?;
            Some(crate::plugins::dirs(&dir).into_iter().map(|(name, _)| (name, true)).collect())
        }
    }
}

pub fn plugins(agents: &[&str], home: &Path, stack: Option<&Path>) -> Items {
    let market = stack.and_then(|s| crate::plugins::market_in(s).ok());
    let found: Vec<_> = thread::scope(|scope| {
        let reads: Vec<_> = agents.iter().map(|agent| (*agent, scope.spawn(|| agent_plugins(agent, home)))).collect();
        reads.into_iter().map(|(agent, read)| (agent, read.join().ok().flatten())).collect()
    });
    let mut read = Vec::new();
    let mut rows: BTreeMap<String, Value> = BTreeMap::new();
    for (agent, list) in found {
        let Some(list) = list else { continue };
        read.push(agent.to_string());
        for (id, on) in list {
            let id = market.iter().fold(id, |id, m| crate::plugins::stack_id(m, id));
            let (name, source) = id.split_once('@').unwrap_or((&id, ""));
            let row = rows.entry(id.clone()).or_insert_with(|| {
                json!({
                    "id": id,
                    "name": name,
                    "source": source,
                    "inStack": market.as_ref().is_some_and(|m| m.name == source),
                    "agents": {},
                })
            });
            row["agents"][agent] = json!(state(on));
        }
    }
    Items { rows: rows.into_values().collect(), read }
}

fn real(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

fn skill_folders(home: &Path, places: &[&str]) -> Vec<(String, PathBuf, &'static str)> {
    let mut found: Vec<(String, PathBuf, &'static str)> = Vec::new();
    for place in places {
        let dir = home.join(place);
        let source = if place.ends_with("/.system") { "built-in" } else { "computer" };
        let accounts = crate::plugins::dirs(&dir.join("synced")).into_iter().map(|(_, path)| (path, "account"));
        for (dir, source) in std::iter::once((dir.clone(), source)).chain(accounts) {
            for (name, path) in crate::plugins::dirs(&dir) {
                if path.join("SKILL.md").is_file() && !found.iter().any(|(n, _, s)| *n == name && *s == source) {
                    found.push((name, path, source));
                }
            }
        }
    }
    found
}

pub fn skills(agents: &[&str], home: &Path, stack: Option<&Path>) -> Items {
    let overrides = read_json(&claude_home(home).join("settings.json"))["skillOverrides"].clone();
    let stack = stack.map(real);
    let mut read = Vec::new();
    let mut rows: BTreeMap<(String, PathBuf), Value> = BTreeMap::new();
    for agent in agents {
        let Some(places) = acts(agent).home_setup().skills else { continue };
        read.push(agent.to_string());
        let folders: Vec<_> = if matches!(*agent, "claude" | "codex") {
            skill_folders(home, places)
                .into_iter()
                .map(|(name, path, source)| {
                    let on = *agent != "claude" || overrides[&name] != "off";
                    (name, path, source, on)
                })
                .collect()
        } else {
            crate::plugins::home_skills(agent, home)
                .into_iter()
                .map(|(name, path, on)| (name, path, "computer", on))
                .collect()
        };
        for (name, path, source, on) in folders {
            let folder = real(&path);
            let in_stack = stack.as_ref().is_some_and(|s| folder.starts_with(s));
            let row = rows.entry((name.clone(), folder.clone())).or_insert_with(|| {
                let text = fs::read_to_string(folder.join("SKILL.md")).unwrap_or_default();
                let description = plain_text(&frontmatter(&text, "description"));
                let active =
                    if loads_alone(&folder, &text) { rough_tokens(&format!("{name} {description}")) } else { 0 };
                json!({
                    "name": name,
                    "description": description,
                    "active": active,
                    "lazy": rough_tokens(without_frontmatter(&text)),
                    "source": if in_stack { "stack" } else { source },
                    "inStack": in_stack,
                    "path": short(&path),
                    "agents": {},
                })
            });
            row["agents"][*agent] = json!(state(on));
        }
    }
    Items { rows: rows.into_values().collect(), read }
}

pub fn files(agents: &[&str], home: &Path) -> Vec<Value> {
    let mut found = Vec::new();
    for agent in agents {
        let setup = acts(agent).home_setup();
        let instructions = setup.instructions.iter().map(|path| ("instructions", *path));
        for (kind, path) in instructions.chain(setup.configs.iter().copied()) {
            let full = home.join(path);
            if !full.is_file() || looks_secret(path.rsplit('/').next().unwrap_or(path)) {
                continue;
            }
            let link = fs::read_link(&full).ok().map(|target| short(&target));
            let shown = format!("~/{path}");
            found.push(json!({ "id": shown, "path": shown, "agent": agent, "kind": kind, "link": link }));
        }
    }
    found
}

const BYTES_PER_TOKEN: usize = 4;

fn rough_tokens(text: &str) -> usize {
    text.trim().chars().count().div_ceil(BYTES_PER_TOKEN)
}

fn without_frontmatter(text: &str) -> &str {
    text.strip_prefix("---\n").and_then(|rest| rest.split_once("\n---")).map_or(text, |(_, body)| body)
}

fn loads_alone(folder: &Path, text: &str) -> bool {
    let yaml = fs::read_to_string(folder.join("agents/openai.yaml")).unwrap_or_default();
    let off = yaml.lines().any(|line| line.trim().starts_with("allow_implicit_invocation: false"));
    frontmatter(text, "disable-model-invocation") != "true" || !off
}

pub fn places_of(agents: &[&str], home: &Path, folder: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = agents
        .iter()
        .filter_map(|agent| acts(agent).home_setup().skills)
        .flatten()
        .flat_map(|place| skill_folders(home, &[place]))
        .map(|(_, path, _)| path)
        .filter(|path| real(path) == folder)
        .collect();
    found.sort();
    found.dedup();
    found
}

fn plain_text(value: &str) -> String {
    serde_json::from_str(value).unwrap_or_else(|_| value.trim_matches(['"', '\'']).to_string())
}
