pub mod claude;
pub mod codex;
pub(super) mod project_lists;
pub mod project_mcp;
pub mod project_skills;
mod references;
pub mod standard;
pub use codex::trusted_by_mode;
use project_mcp::Format::*;

use super::*;
use crate::mode::ModeAsk;
use crate::mode::skip_loaded::Loaded;
use std::collections::BTreeSet;
use whystack_stack::stack_files::strings;

pub const ONLY_SKILLS: [&str; 7] =
    ["skills", "plugin.json", ".claude-plugin", ".codex-plugin", "README.md", "LICENSE", ".DS_Store"];

pub struct OwnedFile {
    pub rel: &'static str,
    pub remove_empty: bool,
    pub prune: usize,
}

impl OwnedFile {
    fn checked_path(&self, dir: &Path) -> Result<PathBuf, String> {
        let path = dir.join(self.rel);
        whystack_projects::files::no_links_between(dir, &path)?;
        if path.is_symlink() {
            return Err(format!("{} is a symbolic link. Nothing changed", short(&path)));
        }
        Ok(path)
    }
}

pub struct ModeJob<'a> {
    pub dir: &'a Path,
    pub ask: &'a ModeAsk,
    pub values: &'a Value,
    pub skills: &'a BTreeMap<String, skip_loaded::Text>,
    pub servers: &'a serde_json::Map<String, Value>,
    pub agents: &'a crate::utils::run_context::Agents,
    pub mcp_off: &'a [String],
    pub defaults: &'a Value,
    pub codex_trust: &'a str,
    pub tracked: &'a [String],
}

impl ModeJob<'_> {
    pub fn default_of(&self, id: &str) -> Option<&Value> {
        self.defaults.get(id)
    }
}

pub trait ModeAdapter: Sync {
    fn id(&self) -> &'static str;

    fn project_ids(&self) -> &'static [&'static str] {
        &[]
    }

    fn settings(&self) -> Option<OwnedFile> {
        None
    }

    fn skill_folder(&self) -> Option<&'static str> {
        None
    }

    fn old<'a>(&self, row: &'a ProjectMode) -> Option<&'a Value> {
        row.old(self.id())
    }

    fn gone(&self, _home: &Path, _dir: &Path, _owned: &ProjectMode) -> Vec<crate::utils::run_context::Expect> {
        Vec::new()
    }

    fn page_fields(&self, _row: &ProjectMode) -> Vec<(&'static str, Value)> {
        Vec::new()
    }

    fn values(&self, _pick: &Value) -> Value {
        json!({})
    }

    fn loaded(&self, _ctx: &mut Ctx, _dir: &Path) -> Loaded {
        Loaded::default()
    }

    fn plugin_folder(&self, _home: &Path, _id: &str) -> Option<PathBuf> {
        None
    }

    fn can_turn_off(&self, _skill: &Path, _dir: &Path) -> bool {
        false
    }

    fn skills_off(&self, _skills: &BTreeSet<PathBuf>) -> Value {
        json!({})
    }

    fn ready(&self, _ctx: &mut Ctx, _owned: &ProjectMode) -> Result<(), String> {
        Ok(())
    }

    fn apply(&self, _ctx: &mut Ctx, _job: &ModeJob, _row: &mut ProjectMode) -> Result<(), String> {
        Ok(())
    }

    fn unuse(&self, _ctx: &mut Ctx, _dir: &Path, _owned: &ProjectMode) -> Result<(), String> {
        Ok(())
    }

    fn forget(&self, _ctx: &mut Ctx, _row: &ProjectMode) -> Result<(), String> {
        Ok(())
    }
}

pub fn all() -> &'static [&'static dyn ModeAdapter] {
    ALL
}

pub const INSTRUCTIONS: (&str, &str) = ("CLAUDE.md", "AGENTS.md");

pub fn instructions(dir: &Path) -> Value {
    let (claude, agents) = (dir.join(INSTRUCTIONS.0), dir.join(INSTRUCTIONS.1));
    let same = agents.is_file()
        && (claude.canonicalize().ok() == agents.canonicalize().ok()
            || std::fs::read_to_string(&claude).is_ok_and(|text| text.contains("@AGENTS.md")));
    json!({"agents_md": agents.is_file(), "claude_md": claude.is_file() && !same})
}

pub fn absent(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
}

pub fn valid(ctx: &mut Ctx, path: &Path) -> bool {
    !ctx.view.exists(path) || ctx.read_json(path).is_ok()
}

pub fn kind_of(path: &Path) -> &'static str {
    if path.extension().is_some_and(|e| e == "toml") { "TOML" } else { "JSON" }
}

pub fn names(list: &[String]) -> String {
    list.join(", ")
}

pub fn minus(want: &[String], have: &[String]) -> Vec<String> {
    want.iter().filter(|n| !have.contains(n)).cloned().collect()
}

pub fn without(list: &Value, gone: &[String]) -> Vec<String> {
    strings(list).into_iter().filter(|n| !gone.contains(n)).collect()
}

pub fn plugin_map(pick: &Value, on: Value, off: Value) -> Option<Value> {
    let mut map = serde_json::Map::new();
    for p in strings(&pick["plugins"]) {
        map.insert(p, on.clone());
    }
    for p in strings(&pick["offPlugins"]) {
        map.insert(p, off.clone());
    }
    (!map.is_empty()).then_some(Value::Object(map))
}

pub fn loaded(dir: &Path, home: &Path, folder: &str) -> Vec<PathBuf> {
    let above = whystack_providers::plugins::up_to_repo_root(dir).into_iter();
    above.chain([home]).map(|d| d.join(folder).join("skills")).collect()
}

pub fn write_keys(ctx: &mut Ctx, file: &Path, keys: &Value, base: Option<&Value>) -> Result<Value, String> {
    write_paths(ctx, file, keys, base, &json_paths::leaf_paths(keys))
}

fn write_paths(
    ctx: &mut Ctx,
    file: &Path,
    keys: &Value,
    base: Option<&Value>,
    paths: &[json_paths::Path],
) -> Result<Value, String> {
    let have = ctx.read_json(file)?.unwrap_or(json!({}));
    let mut old = json_paths::keep_old(base.unwrap_or(&have), paths);
    ctx.write_json(file, &json_paths::merge(&have, keys))?;
    json_paths::note_wrote(&mut old, &ctx.read_json(file)?.unwrap_or_default());
    Ok(old)
}

pub fn put_back(ctx: &mut Ctx, dir: &Path, file: &OwnedFile, old: &Value) -> Result<(), String> {
    let path = file.checked_path(dir)?;
    let Some(have) = ctx.read_json(&path)? else {
        return Ok(());
    };
    let mut old = old.clone();
    for entry in old.as_array_mut().into_iter().flatten().filter(|e| e.get("added").is_some()) {
        let now = json_paths::get(&have, &json_paths::path_of(entry));
        let value = project_lists::restore(entry, now);
        entry["had"] = json!(value.is_some());
        entry["value"] = value.unwrap_or_default();
    }
    let mut left = json_paths::put_back(&have, &old);
    for empty in old.as_array().into_iter().flatten().filter_map(|entry| entry.get("emptyParent")) {
        let path = strings(empty);
        if json_paths::get(&have, &path).is_some_and(Value::is_object) && json_paths::get(&left, &path).is_none() {
            json_paths::set(&mut left, &path, json!({}));
        }
    }
    if left == json!({}) && file.remove_empty {
        ctx.view.remove(&path)?;
        prune_dirs(ctx, &path, file.prune);
        return Ok(());
    }
    if left == have {
        return Ok(());
    }
    ctx.write_json(&path, &left)
}

pub fn prune_dirs(ctx: &mut Ctx, file: &Path, count: usize) {
    let mut at = file.to_path_buf();
    for _ in 0..count {
        match at.parent() {
            Some(p) => {
                ctx.view.rmdir(p);
                at = p.to_path_buf();
            }
            None => break,
        }
    }
}

pub fn main_default(ctx: &Ctx, main: &Path, writer: &dyn ModeAdapter) -> Result<Option<Value>, String> {
    let Some(owned_file) = writer.settings() else {
        return Ok(None);
    };
    let file = main.join(owned_file.rel);
    let have = if file.is_file() {
        let raw = fs::read_to_string(&file).unwrap_or_default();
        config_text::parse(&file, &raw).ok_or_else(|| {
            format!(
                "{} is not valid {}, so whystack cannot read the default of the project. Nothing changed",
                short(&file),
                kind_of(&file)
            )
        })?
    } else {
        json!({})
    };
    let state = ctx.owned(main)?;
    let old = state.as_ref().filter(|s| s.has_mode() && s.dir == main).and_then(|s| writer.old(s));
    Ok(Some(match old {
        Some(old) => json_paths::put_back(&have, old),
        None => have,
    }))
}

pub fn main_defaults(ctx: &Ctx, main: Option<&Path>) -> Result<Value, String> {
    let mut out = serde_json::Map::new();
    for writer in main.iter().flat_map(|_| all()) {
        if writer.project_ids().is_empty()
            && let Some(value) = main_default(ctx, main.unwrap_or(Path::new("")), *writer)?
        {
            out.insert(writer.id().to_string(), value);
        }
    }
    Ok(Value::Object(out))
}

const ALL: &[&dyn ModeAdapter] = &[
    &claude::Claude,
    &codex::Codex,
    &standard::Standard,
    &Shared,
    &VsCode,
    &Cursor,
    &Grok,
    &OpenCode,
    &Antigravity,
    &Pi,
];

#[cfg(test)]
mod skill_tests;
#[cfg(test)]
mod tests;
