use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use whystack_base::run_program::{self, Spec};
use whystack_base::whystack_folders::state_dir;
use whystack_stack::find_stack::{home, short};

pub mod acp_registry;
pub mod adapters;
pub mod agent_port;
pub mod connected_agents;
mod find_agents;
mod saved_status;
mod sign_in;

pub use adapters::{AGENTS, Agent, Install, acts};
pub use find_agents::*;
pub use saved_status::*;
pub use sign_in::*;

#[cfg(test)]
mod tests;
