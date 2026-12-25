use super::mode_page::mode_ask;
use super::skip_loaded::{Bundle, Text};
use super::*;
use crate::utils::plan_outcome::Job;
use std::collections::{BTreeMap, BTreeSet};
use whystack_providers::plugins::weigh;

pub struct Found<'a> {
    pub writer: &'a dyn adapters::ModeAdapter,
    pub folders: &'a [(PathBuf, BTreeMap<String, Text>)],
    pub old: &'a [Bundle],
    pub new: &'a [Bundle],
    pub repeated: &'a [String],
    pub again: &'a [String],
    pub covered: &'a [String],
    pub loose_off: &'a BTreeSet<PathBuf>,
}

struct Copy<'a> {
    from: String,
    plugin: Option<&'a str>,
    adds: bool,
    on: bool,
    locked: bool,
    skill: &'a Text,
}

fn place(folder: &Path, skill: &Text, dir: &Path, home: &Path, core: &BTreeSet<PathBuf>) -> String {
    let real = skill.dir.canonicalize().unwrap_or_else(|_| skill.dir.clone());
    if core.contains(&real) {
        "Core".into()
    } else if folder.starts_with(dir) {
        "This project".into()
    } else if folder.parent().and_then(Path::parent) == Some(home) {
        "This computer".into()
    } else {
        whystack_stack::find_stack::short(folder)
    }
}

fn about(folder: Option<&PathBuf>) -> String {
    let read = |file: &str| {
        let text = fs::read_to_string(folder?.join(file)).ok()?;
        serde_json::from_str::<Value>(&text).ok()?["description"].as_str().map(str::to_string)
    };
    crate::registries::adapters::marketplaces::MANIFESTS.into_iter().find_map(read).unwrap_or_default()
}

impl Found<'_> {
    fn copies(&self, dir: &Path, home: &Path, core: &BTreeSet<PathBuf>) -> BTreeMap<&str, Vec<Copy<'_>>> {
        let mut copies: BTreeMap<&str, Vec<Copy>> = BTreeMap::new();
        for (folder, skills) in self.folders {
            for (name, skill) in skills {
                let from = place(folder, skill, dir, home, core);
                let (on, locked) = (!self.loose_off.contains(&skill.dir), !self.writer.can_turn_off(&skill.dir, dir));
                copies.entry(name).or_default().push(Copy { from, plugin: None, adds: false, on, locked, skill });
            }
        }
        for (bundles, adds) in [(self.old, false), (self.new, true)] {
            for Bundle { id, skills, on, .. } in bundles {
                for (name, skill) in skills {
                    let from = id.split('@').next().unwrap_or_default().to_string();
                    let copy = Copy { from, plugin: Some(id), adds, on: *on, locked: true, skill };
                    copies.entry(name).or_default().push(copy);
                }
            }
        }
        copies.retain(|_, list| list.len() > 1 && list.iter().any(|c| c.adds));
        copies
    }

    pub fn json(&self, stack: &Stack, dir: &Path, home: &Path) -> Value {
        let core = whystack_stack::registry::skill_dirs(&stack.root, "core");
        let core: BTreeSet<PathBuf> = core.into_iter().filter_map(|d| d.canonicalize().ok()).collect();
        let copies = self.copies(dir, home, &core);
        let agents = BTreeSet::from([self.writer.id()]);
        let mut skills = Vec::new();
        for (name, list) in &copies {
            let added: BTreeSet<&str> = list.iter().filter(|c| c.adds).map(|c| c.skill.text.as_str()).collect();
            for copy in list {
                let mut row = weigh(name, &copy.skill.dir, &agents);
                row["from"] = json!(copy.from);
                row["plugin"] = json!(copy.plugin);
                row["adds"] = json!(copy.adds);
                row["on"] = json!(copy.on);
                row["locked"] = json!(copy.locked);
                row["same"] = json!(added.contains(copy.skill.text.as_str()));
                row["path"] = json!(copy.skill.dir);
                skills.push(row);
            }
        }
        let mut plugins = Vec::new();
        for (bundle, adds) in self.old.iter().map(|b| (b, false)).chain(self.new.iter().map(|b| (b, true))) {
            let id = &bundle.id;
            let mine = |list: &&Vec<Copy>| list.iter().any(|c| c.plugin == Some(id.as_str()));
            let shared: Vec<&str> = copies.iter().filter(|(_, list)| mine(list)).map(|(name, _)| *name).collect();
            let others = copies.values().filter(mine).flatten().filter(|c| c.plugin != Some(id.as_str()));
            let others: BTreeSet<&str> = others.map(|c| c.plugin.unwrap_or(&c.from)).collect();
            let repeated = self.repeated.contains(id);
            if !repeated && shared.is_empty() {
                continue;
            }
            let weights = bundle.skills.iter().map(|(name, skill)| weigh(name, &skill.dir, &agents));
            let (always, per_use) = weights.fold((0, 0), |(always, per_use), row| {
                let tokens = |key: &str| row[key].as_u64().unwrap_or_default();
                (always + tokens("always"), per_use + tokens("perUse"))
            });
            plugins.push(json!({
                "always": always, "perUse": per_use,
                "id": id, "adds": adds, "on": bundle.on, "again": repeated.then(|| self.again.contains(id)),
                "covered": self.covered.contains(id), "about": about(bundle.folder.as_ref()),
                "skills": bundle.skills.len(), "shared": shared, "others": others,
            }));
        }
        json!({ "agent": self.writer.id(), "plugins": plugins, "skills": skills })
    }
}

pub fn duplicates_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let (_, ask) = mode_ask(&value)?;
    let mut ctx = Ctx::new(Env::load()?, ask.kind(), true)?;
    ctx.dry = false;
    ask.run(&mut ctx, true)?;
    Ok(json!({ "agents": ctx.domain.duplicates, "choices": ctx.domain.choices }).to_string())
}
