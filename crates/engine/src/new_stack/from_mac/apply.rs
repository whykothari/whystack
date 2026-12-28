use super::{Move, Room, STALE, Want, build::build};
use crate::device::adapters::hooks::import::Edits;
use crate::device::{Ctx, DeviceState, HISTORY, link_stack};
use crate::new_stack::own_history;
use crate::utils::run_acts::Act;
use crate::{Job, Line, apply_with, staged_files::outcome_result};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use whystack_base::{page_settings, whystack_folders};
use whystack_providers::agents::connected_agents::{self, State};
use whystack_stack::find_stack::{self, short};
use whystack_stack::registry::SKILLS;

struct Import {
    moves: Vec<Move>,
    rules: Vec<PathBuf>,
    edits: Edits,
}

impl Import {
    fn wanted(&self, ctx: &Ctx, act: &Act) -> bool {
        let Act::Link { dst, .. } = act else { return true };
        fs::symlink_metadata(dst).is_err()
            || dst.starts_with(ctx.env.home.join(".local/bin"))
            || self.rules.contains(dst)
            || self.moves.iter().any(|m| m.from == *dst)
    }
}

impl Job for Import {
    type State = DeviceState;

    fn kind(&self) -> &'static str {
        "import"
    }

    fn history(&self) -> &'static str {
        HISTORY
    }

    fn run(&self, ctx: &mut Ctx, _applying: bool) -> Result<(bool, Vec<String>), String> {
        ctx.domain.exact = true;
        for (path, (old, new)) in &self.edits {
            if ctx.view.read(path)? != *old {
                return Err(STALE.into());
            }
            ctx.view.write(path, new)?;
            ctx.log_change(path, "device->repo", "moved items into the stack");
        }
        let skills = ctx.env.repo().join(SKILLS);
        for m in self.moves.iter().filter(|m| m.relink) {
            ctx.act(Act::Link { src: skills.join(&m.skill), dst: m.from.clone() });
            if !m.keep {
                ctx.act(Act::Unlink { path: m.from.clone() });
            }
        }
        if !link_stack::run(ctx, false)? {
            let why = ctx.out.iter().rev().find_map(|line| match line {
                Line::Say(text) if text.contains("marketplace") => Some(text.clone()),
                _ => None,
            });
            return Err(why.unwrap_or_else(|| "an agent did not take the plugins of the stack".into()));
        }
        let acts = std::mem::take(&mut ctx.acts);
        let (keep, drop): (Vec<_>, Vec<_>) = acts.into_iter().partition(|act| self.wanted(ctx, act));
        if let Some(links) = &mut ctx.domain.links {
            links.retain(|dst, _| !drop.iter().any(|act| matches!(act, Act::Link { dst: d, .. } if d == dst)));
        }
        ctx.acts = keep;
        Ok((true, Vec::new()))
    }
}

fn run(job: &Import, before: Option<State>, agents: &[String]) -> Result<Vec<String>, String> {
    let mut state = before.unwrap_or_default();
    for id in agents {
        state.set(id, true);
        if !state.seen.contains(id) {
            state.seen.push(id.clone());
        }
    }
    connected_agents::store(&state)?;
    let env = crate::Env::load()?;
    let outcome = apply_with(env, job, None);
    let said = outcome.out.iter().filter_map(|l| match l {
        Line::Say(text) => Some(text.clone()),
        Line::Raw(_) => None,
    });
    let said = said.collect();
    outcome_result(outcome).map(|()| said)
}

fn take_back(dir: &Path) {
    let _ = fs::remove_dir_all(dir);
    find_stack::load();
}

pub fn apply(want: &Want, sum: Option<&str>) -> Result<Vec<String>, String> {
    let home = whystack_folders::whystack_home().ok_or("cannot find your home folder")?;
    let dir = home.join("stack");
    if fs::symlink_metadata(&dir).is_ok_and(|m| m.file_type().is_symlink())
        || fs::read_dir(&dir).is_ok_and(|mut d| d.next().is_some())
    {
        return Err(format!("{} is not empty", dir.display()));
    }
    fs::create_dir_all(&home).map_err(|e| format!("cannot make {}: {e}", home.display()))?;
    let room = Room::new(&home)?;
    let built = build(&room.0, want)?;
    if sum.is_some_and(|sum| sum != built.sum) {
        return Err(STALE.into());
    }
    own_history(&built.stack)?;
    let before = connected_agents::load();
    if dir.is_dir() {
        fs::remove_dir(&dir).map_err(|e| format!("cannot replace {}: {e}", dir.display()))?;
    }
    fs::rename(&built.stack, &dir).map_err(|e| format!("cannot move the stack to {}: {e}", dir.display()))?;
    find_stack::load();
    let job = Import { moves: built.moves, rules: built.rules, edits: built.edits };
    let mut said = run(&job, before, &want.agents).inspect_err(|_| take_back(&dir))?;
    said.push(format!("put your stack in {}. To put your files back, run whystack undo --computer", short(&dir)));
    Ok(said)
}

pub fn setup_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    if value["kind"] != "mac" {
        return find_stack::setup_json(body);
    }
    let sum = value["sum"].as_str().ok_or("look at the preview first")?;
    let said = apply(&Want::from_body(&value)?, Some(sum))?;
    if let Err(e) = page_settings::stack_changed() {
        eprintln!("whystack-ui: {e}");
    }
    let dir = find_stack::root()?;
    Ok(json!({ "repo": short(&dir), "output": said.join("\n") }).to_string())
}
