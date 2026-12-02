use crate::mac::state_dir;
use crate::providers::{PROVIDERS, checks_login, save};
use serde_json::{Value, json};
use std::fs;
use std::sync::Mutex;

mod event;
pub use event::*;

#[cfg(test)]
mod tests;
