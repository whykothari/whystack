use crate::mac::state_dir;
use crate::runner::{self, Spec};
use crate::setup::{home, short};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

mod provider;
mod status;
pub use provider::*;
pub use status::*;

#[cfg(test)]
mod tests;
