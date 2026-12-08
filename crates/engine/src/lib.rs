use whystack_base::json_paths::{self, pretty};
use whystack_base::config_text;
use whystack_projects::mode_record::{self, Owned};
use whystack_projects::{git_worktrees, project};
use whystack_base::run_program::{self, Spec};
use whystack_stack::find_stack::short;
use whystack_stack::Stack;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub mod adapters;
pub mod apply;
pub mod edit;
pub mod forget;
pub mod link;
pub mod mcp_switch;
pub mod mode;
pub mod mode_steps;
pub mod modediff;
pub mod modefile;
pub mod own_plugin;
pub mod page;
pub mod plugin_switch;
pub mod plugins;
pub mod project_file;
pub mod port;
pub mod unuse;
pub mod utils;
pub mod values;

pub use apply::*;
pub use utils::plan_outcome::*;
pub use utils::run_acts::Act;
pub use utils::run_context::*;
pub use utils::staged_files::View;
use utils::{change_history, change_lock, run_acts, staged_files, undo_files};

#[cfg(test)]
mod edit_tests;
#[cfg(test)]
mod tests;
