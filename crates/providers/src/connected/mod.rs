use whystack_base::paths::state_dir;
use crate::{AGENTS, checks_login, save};
use serde_json::{Value, json};
use std::fs;
use std::sync::Mutex;

mod event;
pub use event::*;

#[cfg(test)]
mod tests;
