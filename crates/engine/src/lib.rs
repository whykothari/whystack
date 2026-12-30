use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use whystack_base::config_text;
use whystack_base::json_paths::{self, pretty};
use whystack_base::run_program::{self, Spec};
use whystack_projects::{git_worktrees, project};
use whystack_stack::Stack;
use whystack_stack::find_stack::short;

pub mod device;
pub mod mcp_servers;
pub mod mode;
pub mod new_stack;
pub mod plugins;
pub mod registries;
pub mod utils;
pub mod versions;

pub use utils::plan_outcome::*;
use utils::run_acts::Act;
pub use utils::run_context::*;
use utils::staged_files::View;
use utils::{change_history, day_one, staged_files, undo_files};

pub fn texts(out: &[Line]) -> Vec<String> {
    out.iter()
        .map(|line| match line {
            Line::Say(text) | Line::Raw(text) => text.clone(),
        })
        .collect()
}

pub fn undo(env: Env, project: &Path) -> Result<Vec<Line>, String> {
    undo_files::undo(
        env,
        project,
        |tx, row, dir, key| {
            if row.table == device::HISTORY
                && let Some(before) = row.before.as_ref().filter(|b| b["links"].is_array())
            {
                return device::device_state::restore(tx, before);
            }
            mode::mode_state::restore_before(tx, row, dir, key)
        },
        |db, dir| mode::project_modes::load(db, dir).ok().flatten().and_then(|row| row.id),
    )
}
