use super::duplicates::Found;
use super::*;
use adapters::ModeAdapter;
use std::collections::{BTreeMap, BTreeSet};
use whystack_providers::plugins::{plugin_skills, skills_in};
use whystack_stack::stack_files::strings;

#[derive(Default)]
pub struct Loaded {
    pub plugins: Vec<String>,
    pub skills: Vec<PathBuf>,
    pub off: BTreeSet<String>,
    pub off_folders: BTreeSet<PathBuf>,
}

#[derive(Clone, Debug, Default)]
pub struct Choices {
    pub add: BTreeMap<String, bool>,
    pub off: Vec<String>,
    pub loose: BTreeMap<String, bool>,
}

impl Choices {
    pub fn from_json(value: &Value) -> Result<Choices, String> {
        let switches = |key: &str| {
            let Some(value) = value.get(key) else { return Ok(BTreeMap::new()) };
            serde_json::from_value(value.clone()).map_err(|e| format!("duplicates.{key}: {e}"))
        };
        Ok(Choices { add: switches("add")?, off: strings(&value["off"]), loose: switches("loose")? })
    }

    pub fn to_json(&self) -> Value {
        json!({ "add": self.add, "off": self.off, "loose": self.loose })
    }

    pub fn of(ask: &ModeAsk, name: &str, before: Option<&ProjectMode>) -> Choices {
        let same_mode = before.filter(|row| row.name.as_deref() == Some(name));
        let saved = same_mode.and_then(|row| Choices::from_json(&row.duplicates).ok());
        ask.duplicates.clone().or(saved).unwrap_or_default()
    }
}

pub struct Text {
    pub dir: PathBuf,
    pub text: String,
}

type Texts = BTreeMap<String, BTreeSet<String>>;

pub struct Bundle {
    pub id: String,
    pub folder: Option<PathBuf>,
    pub skills: BTreeMap<String, Text>,
    pub on: bool,
    only_skills: bool,
}

fn read(skills: impl IntoIterator<Item = (String, PathBuf)>) -> BTreeMap<String, Text> {
    let text = |(name, dir): (String, PathBuf)| {
        let text = fs::read_to_string(dir.join("SKILL.md")).ok()?;
        Some((name, Text { dir, text }))
    };
    skills.into_iter().filter_map(text).collect()
}

fn source(stack: &Stack, id: &str) -> Option<PathBuf> {
    let market = stack.market["name"].as_str().unwrap_or_default();
    let name = id.strip_suffix(&format!("@{market}"));
    let plugins = stack.plugins();
    let source = plugins.iter().find(|p| p.get("name").and_then(Value::as_str) == name && name.is_some());
    source.and_then(|p| p.get("source")?.as_str()).map(|s| stack.root.join(s))
}

pub fn picked_skills(stack: &Stack, pick: &Value) -> BTreeMap<String, Text> {
    let mut skills = BTreeMap::new();
    for id in strings(&pick["plugins"]) {
        if let Some(folder) = source(stack, &id) {
            for (name, skill) in read(plugin_skills(&folder)) {
                skills.entry(name).or_insert(skill);
            }
        }
    }
    skills
}

fn bundle(stack: &Stack, home: &Path, writer: &dyn ModeAdapter, id: &str) -> Bundle {
    let own = source(stack, id);
    let only_skills = own.as_ref().and_then(|folder| fs::read_dir(folder).ok()).is_some_and(|entries| {
        entries
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .all(|file| adapters::ONLY_SKILLS.contains(&file.as_str()) || file.ends_with(".toml"))
    });
    let folder = own.or_else(|| writer.plugin_folder(home, id));
    let skills = folder.as_deref().map(|f| read(plugin_skills(f))).unwrap_or_default();
    Bundle { id: id.to_string(), folder, skills, on: true, only_skills }
}

fn add(texts: &mut Texts, skills: &BTreeMap<String, Text>) {
    for (name, skill) in skills {
        texts.entry(name.clone()).or_default().insert(skill.text.clone());
    }
}

pub fn values(ctx: &mut Ctx, stack: &Stack, dir: &Path, pick: &Value, choices: &Choices) -> Value {
    let agents = ctx.env.agents();
    let mut all = serde_json::Map::new();
    for writer in adapters::all() {
        let on = writer.project_ids().is_empty() && agents.on(writer.id());
        let value = if on { agent_values(ctx, stack, dir, pick, choices, *writer) } else { json!({}) };
        all.insert(writer.id().to_string(), value);
    }
    all.into()
}

fn agent_values(
    ctx: &mut Ctx,
    stack: &Stack,
    dir: &Path,
    pick: &Value,
    choices: &Choices,
    writer: &dyn ModeAdapter,
) -> Value {
    let loaded = writer.loaded(ctx, dir);
    let agent = whystack_providers::agents::connected_agents::name_of(writer.id());
    let home = ctx.env.home.clone();
    let picked = strings(&pick["plugins"]);
    let mut loose = Texts::new();
    let mut folders = Vec::new();
    for folder in &loaded.skills {
        let mut skills = read(skills_in(folder));
        let off = |dir: &Path| dir.canonicalize().is_ok_and(|dir| loaded.off_folders.contains(&dir));
        skills.retain(|name, skill| !loaded.off.contains(name) && !off(&skill.dir));
        add(&mut loose, &skills);
        folders.push((folder.clone(), skills));
    }
    let picked_off = |id: &String| choices.off.contains(id) && !picked.contains(id);
    let mut have = loose.clone();
    let mut old: Vec<Bundle> = loaded.plugins.iter().map(|id| bundle(stack, &home, writer, id)).collect();
    for b in &mut old {
        b.on = !picked_off(&b.id);
        if b.on {
            add(&mut have, &b.skills);
        }
    }
    let (on, mut new): (Vec<_>, Vec<_>) = picked.iter().cloned().partition(|id| loaded.plugins.contains(id));
    let mut bundles: Vec<Bundle> = new.iter().map(|id| bundle(stack, &home, writer, id)).collect();
    bundles.sort_by_key(|b| std::cmp::Reverse(b.skills.len()));
    let (mut covered, mut twice) = (Vec::new(), BTreeSet::new());
    for b in &mut bundles {
        let has = |(name, skill): (&String, &Text)| have.get(name).is_some_and(|texts| texts.contains(&skill.text));
        let all = b.only_skills && !b.skills.is_empty() && b.skills.iter().all(has);
        b.on = choices.add.get(&b.id).copied().unwrap_or(!all);
        if all {
            covered.push(b.id.clone());
        }
        if !b.on {
            continue;
        }
        twice.extend(b.skills.iter().filter_map(|(name, skill)| {
            let copies = loose.get(name)?;
            let same = copies.len() == 1 && copies.contains(&skill.text);
            (!choices.loose.get(name).copied().unwrap_or(!same)).then(|| name.clone())
        }));
        add(&mut have, &b.skills);
    }
    let copies = folders.iter().flat_map(|(_, skills)| skills).filter(|(name, _)| twice.contains(*name));
    let off: BTreeSet<PathBuf> =
        copies.map(|(_, skill)| skill.dir.clone()).filter(|skill| writer.can_turn_off(skill, dir)).collect();
    let skills_off = if off.is_empty() { json!({}) } else { writer.skills_off(&off) };
    let again: Vec<String> = on.iter().filter(|id| choices.add.get(*id) == Some(&true)).cloned().collect();
    let found = Found {
        writer,
        folders: &folders,
        old: &old,
        new: &bundles,
        repeated: &on,
        again: &again,
        covered: &covered,
        loose_off: &off,
    };
    ctx.domain.duplicates.push(found.json(stack, dir, &home));
    let left_out: Vec<String> = bundles.iter().filter(|b| !b.on).map(|b| b.id.clone()).collect();
    new.retain(|id| !left_out.contains(id));
    let (skip, unwanted): (Vec<_>, Vec<_>) = left_out.into_iter().partition(|id| covered.contains(id));
    let on = adapters::minus(&on, &again);
    new.extend(again);
    let plugins_off: Vec<String> = old.iter().filter(|b| !b.on).map(|b| b.id.clone()).collect();
    for (what, ids) in [
        ("has these plugins on already, so the mode does not add them", &on),
        ("loads every skill of these plugins already, so the mode does not add them", &skip),
        ("does not get these plugins of the mode, because you left them out", &unwanted),
        ("turns off these plugins in this project", &plugins_off),
    ] {
        if !ids.is_empty() {
            ctx.say(format!("{agent} {what}: {}", adapters::names(ids)));
        }
    }
    let mut pick = pick.clone();
    pick["plugins"] = json!(new);
    pick["offPlugins"] = json!([strings(&pick["offPlugins"]), plugins_off].concat());
    if !off.is_empty() {
        let names: BTreeSet<&str> = off.iter().filter_map(|skill| skill.file_name()?.to_str()).collect();
        let names: Vec<String> = names.into_iter().map(str::to_string).collect();
        ctx.say(format!(
            "the mode brings its own copy of these skills, so {agent} turns off the other copy here: {}",
            adapters::names(&names)
        ));
    }
    json_paths::merge(&writer.values(&pick), &skills_off)
}

#[cfg(test)]
mod tests;
