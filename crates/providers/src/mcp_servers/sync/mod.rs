use whystack_base::whystack_folders::state_dir;
use crate::agents::{find_bin, run_capped_all};
use whystack_base::run_program::{self, Spec};
use whystack_stack::find_stack::{home, stack};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[cfg(not(test))]
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
mod convert_servers;
mod add_to_agents;
mod move_secrets;
mod add_switches;
pub use convert_servers::*;
pub use add_to_agents::*;
pub use move_secrets::*;
pub use add_switches::*;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_more;
