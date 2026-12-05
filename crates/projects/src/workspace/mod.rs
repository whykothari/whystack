use crate::list::project_dir;
use whystack_base::run_program::{self, Spec};
use whystack_stack::find_stack::{home, short};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

mod add_to;
mod list_file;
mod writable;
pub use add_to::*;
pub use list_file::*;
pub use writable::*;

#[cfg(test)]
mod tests;
