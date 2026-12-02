use crate::setup::{root, stack};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

mod inherit_list;
mod parse;
mod skill_off_json;
pub use inherit_list::*;
pub use parse::*;
pub use skill_off_json::*;

#[cfg(test)]
mod tests;
