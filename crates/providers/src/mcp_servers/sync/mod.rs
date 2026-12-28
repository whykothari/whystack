use super::adapters;
pub use crate::agents::adapters::codex::codex_config;
use crate::agents::{find_bin, run_capped_all, save_with};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use whystack_base::run_program::{self, Spec};
use whystack_base::whystack_folders::state_dir;
use whystack_stack::find_stack::{home, stack};

#[cfg(not(test))]
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
mod add_switches;
mod add_to_agents;
mod convert_servers;
mod move_secrets;
mod stack_servers;
pub use add_switches::*;
pub use add_to_agents::*;
pub use convert_servers::*;
pub use move_secrets::*;
pub use stack_servers::*;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_more;
