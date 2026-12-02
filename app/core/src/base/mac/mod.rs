use crate::repo;
use crate::setup::{home, root, short, stack};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

pub const OSASCRIPT: &str = "/usr/bin/osascript";

mod home_dir;
mod preview_json;
pub use home_dir::*;
pub use preview_json::*;

#[cfg(test)]
mod tests;
