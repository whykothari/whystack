use crate::limits::{ask, limits_json, saved_entry};
use crate::{find_bin, run_capped, version};
use whystack_base::run_program::Spec;
use whystack_stack::find_stack::home;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Read;
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

mod claude_kind;
mod codex_reset;
pub use claude_kind::*;
pub use codex_reset::*;

#[cfg(test)]
mod tests;
