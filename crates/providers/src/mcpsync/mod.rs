use whystack_base::whystack_folders::state_dir;
use crate::{find_bin, run_capped_all};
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
mod keychain_save_failed;
mod match_connectors;
mod take_secrets;
mod url_host;
pub use keychain_save_failed::*;
pub use match_connectors::*;
pub use take_secrets::*;
pub use url_host::*;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_more;
