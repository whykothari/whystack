use crate::agents::{AGENTS, app_path, cached_result, find_bin, install_command, run_capped, search_path};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Mutex, MutexGuard, Once};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use whystack_base::job_queue;
use whystack_base::run_program::{self, Spec};
use whystack_base::whystack_folders::state_dir;
use whystack_stack::find_stack::{home, short};

mod install_update;
mod latest_versions;
mod saved_jobs;
mod update_jobs;
mod update_sources;
pub use install_update::*;
pub use latest_versions::*;
pub use saved_jobs::*;
pub use update_jobs::*;
pub use update_sources::*;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_more;
