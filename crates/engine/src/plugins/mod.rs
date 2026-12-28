use crate::*;

pub mod adapters;
pub mod register_plugins;
pub mod switch_plugins;

pub use register_plugins::{outdated, plugin_hash, register};

pub const HISTORY: &str = "plugin_history";
