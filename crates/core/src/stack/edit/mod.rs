use crate::setup::{root, stack};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

mod inherit_list;
mod parse;
mod hooks;
pub use inherit_list::*;
pub use parse::*;
pub use hooks::*;

#[cfg(test)]
mod tests;
