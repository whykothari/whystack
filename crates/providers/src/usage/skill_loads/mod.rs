use crate::agents::{AGENTS, cached_result, load};
use crate::plugins::dirs;
use crate::usage::log_cache::LogCache;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use whystack_base::shell_text::shell_commands;
use whystack_base::whystack_folders::state_dir;
use whystack_stack::find_stack::{home, stack};
use whystack_stack::roles::skills_in;

mod agent_calls;
mod load_totals;
mod project_loads;
mod read_load_logs;
mod skill_paths;
pub(crate) use agent_calls::tool_reads;
pub use load_totals::*;
pub use project_loads::*;
pub use read_load_logs::*;
pub use skill_paths::*;

#[cfg(test)]
mod tests;
