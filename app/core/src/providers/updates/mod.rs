use crate::providers::{
    PROVIDERS, app_path, find_bin, install_command, run_capped, run_capped_all, save_with,
    search_path,
};
use crate::setup::{home, short};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Mutex, MutexGuard, Once};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

mod check_json;
mod refresh_brew_index;
mod run_json;
mod source;
pub use check_json::*;
pub use refresh_brew_index::*;
pub use run_json::*;
pub use source::*;

#[cfg(test)]
mod tests;
