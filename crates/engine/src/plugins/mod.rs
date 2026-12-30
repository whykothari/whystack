use crate::*;

pub mod adapters;
pub mod register_plugins;
pub mod switch_plugins;

pub use register_plugins::{outdated, plugin_hash, register};

pub const HISTORY: &str = "plugin_history";

pub fn run_noted(agent: &str, home: &Path, args: &[&str]) -> Result<(), String> {
    whystack_providers::plugins::run(agent, home, args)?;
    day_one::note_plugin(agent, args)
}
