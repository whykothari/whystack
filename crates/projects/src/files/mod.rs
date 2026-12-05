mod can_write;
mod file_tree;

pub use can_write::*;
pub use file_tree::*;

use crate::project::is_dir_not_link;
use crate::workspace::allowed;
use whystack_base::run_program::{self, Spec};
use whystack_stack::find_stack::short;
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};


