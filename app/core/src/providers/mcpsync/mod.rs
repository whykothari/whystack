use crate::mac::state_dir;
use crate::providers::{find_bin, run_capped_all};
use crate::setup::{home, stack};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

#[cfg(not(test))]
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
mod codex_add;
mod keychain_save_failed;
mod match_connectors;
mod take_secrets;
mod url_host;
pub use codex_add::*;
pub use keychain_save_failed::*;
pub use match_connectors::*;
pub use take_secrets::*;
pub use url_host::*;

#[cfg(test)]
mod tests;
