use crate::*;

pub mod adapters;
pub mod link_stack;
pub mod own_plugin;

pub use link_stack::{Link, Unlink};

pub const HISTORY: &str = "device_history";
