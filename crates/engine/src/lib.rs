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

pub use utils::plan_outcome::*;
use utils::run_acts::Act;
pub use utils::run_context::*;
use utils::staged_files::View;
use utils::{change_history, staged_files, undo_files};

pub fn undo(env: Env, project: &Path) -> Result<Vec<Line>, String> {
    undo_files::undo(env, project, mode::mode_state::restore_before, |db, dir| {
        mode::project_modes::load(db, dir).ok().flatten().and_then(|row| row.id)
    })
}
