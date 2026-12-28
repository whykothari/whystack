pub mod adapters;
mod can_write;
mod file_tree;

pub use adapters::agent_paths::*;
pub use can_write::*;
pub use file_tree::*;

use crate::project::is_dir_not_link;
use crate::workspace::allowed;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use whystack_base::run_program::{self, Spec};
use whystack_stack::find_stack::short;
use whystack_stack::repo::inside;
