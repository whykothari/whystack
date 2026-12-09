pub mod antigravity;
pub mod claude;
pub mod codex;
pub mod copilot;
pub mod cursor;
pub mod mcp_file;
pub mod standard;

use super::*;
use whystack_stack::stack_files::strings;
use crate::mode::ModeAsk;

pub struct OwnedFile {
    pub rel: &'static str,
    pub remove_empty: bool,
    pub prune: usize,
}

pub struct ValueAsk<'a> {
    pub cfg: &'a Value,
    pub pick: &'a Value,
    pub domains: &'a [String],
}

pub struct ModeJob<'a> {
    pub dir: &'a Path,
    pub ask: &'a ModeAsk,
    pub values: &'a Value,
    pub mcp: &'a Value,
    pub mcp_off: &'a [String],
    pub kept: &'a [String],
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

    fn settings(&self) -> Option<OwnedFile> {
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

    fn values(&self, _ctx: &Ctx, _ask: &ValueAsk) -> Value {
        json!({})
    }

    fn ready(&self, _ctx: &mut Ctx, _dir: &Path, _owned: &ProjectMode) -> Result<(), String> {
        Ok(())
    }

    fn apply(&self, _ctx: &mut Ctx, _job: &ModeJob, _row: &mut ProjectMode) -> Result<(), String> {
        Ok(())
    }

    fn unuse(&self, _ctx: &mut Ctx, _dir: &Path, _owned: &ProjectMode, _keep: Option<&Value>) -> Result<Vec<String>, String> {
        Ok(Vec::new())
    }

    fn forget(&self, _ctx: &mut Ctx, _row: &ProjectMode) -> Result<(), String> {
        Ok(())
    }
}

pub fn all() -> &'static [&'static dyn ModeAdapter] {
    ALL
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

pub fn write_keys(ctx: &mut Ctx, file: &Path, keys: &Value, base: Option<&Value>) -> Result<Value, String> {
    let have = ctx.read_json(file)?.unwrap_or(json!({}));
    let mut old = json_paths::keep_old(base.unwrap_or(&have), &json_paths::leaf_paths(keys));
    ctx.write_json(file, &json_paths::merge(&have, keys))?;
    json_paths::note_wrote(&mut old, &ctx.read_json(file)?.unwrap_or_default());
    Ok(old)
}

pub fn put_back(ctx: &mut Ctx, dir: &Path, file: &OwnedFile, old: &Value) -> Result<(), String> {
    let path = dir.join(file.rel);
    let Some(have) = ctx.read_json(&path)? else {
        return Ok(());
    };
    let left = json_paths::put_back(&have, old);
    if left == json!({}) && file.remove_empty {
        ctx.view.remove(&path)?;
        prune_dirs(ctx, &path, file.prune);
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
        if let Some(value) = main_default(ctx, main.unwrap_or(Path::new("")), *writer)? {
            out.insert(writer.id().to_string(), value);
        }
    }
    Ok(Value::Object(out))
}

const ALL: &[&dyn ModeAdapter] = &[
    &claude::Claude,
    &copilot::Copilot,
    &cursor::Cursor,
    &antigravity::Antigravity,
    &codex::Codex,
    &standard::Standard,
];
