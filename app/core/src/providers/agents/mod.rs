use crate::mac::state_dir;
use crate::setup::{home, short};
use serde_json::{Value, json};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

mod provider;
mod status;
pub use provider::*;
pub use status::*;

#[cfg(test)]
mod tests;
