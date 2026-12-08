use whystack_base::json_paths::{self, pretty};
use whystack_base::config_text;
use whystack_projects::{git_worktrees, project};
use whystack_base::run_program::{self, Spec};
use whystack_stack::find_stack::short;
use whystack_stack::Stack;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub mod link;
pub mod mode;
pub mod mcp_switch;
pub mod own_plugin;
pub mod plugin_switch;
pub mod plugins;
pub mod utils;

pub use utils::plan_outcome::*;
pub use utils::run_acts::Act;
pub use utils::run_context::*;
pub use utils::staged_files::View;
use utils::{change_history, staged_files, undo_files};

#[cfg(test)]
mod edit_tests;
#[cfg(test)]
mod tests;

pub fn undo(env: Env, project: &Path) -> Result<Vec<Line>, String> {
    undo_files::undo(env, project, mode::mode_state::restore_before)
}
