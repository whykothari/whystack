use crate::agents::{AGENTS, Install, app_path, find_bin, install_command, run_capped, search_path};
use whystack_base::job_queue;
use whystack_base::run_program::{self, Spec};
use whystack_stack::find_stack::{home, short};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Mutex, MutexGuard, Once};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

mod update_jobs;
mod saved_jobs;
mod latest_versions;
mod install_update;
mod update_sources;
pub use update_jobs::*;
pub use saved_jobs::*;
pub use latest_versions::*;
pub use install_update::*;
pub use update_sources::*;

#[cfg(test)]
mod tests_more;
#[cfg(test)]
mod tests;
