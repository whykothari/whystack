pub use crate::agents::adapters::codex::codex_config;
use crate::agents::run_capped_all;
use serde_json::{Map, Value, json};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;
use whystack_base::run_program::Spec;
use whystack_stack::find_stack::{home, root, short};

mod agent_plugins;
mod edit_codex_config;
mod other_agents;
mod project_skills;
mod skill_sources;
pub use agent_plugins::*;
pub use edit_codex_config::*;
pub use other_agents::*;
pub use project_skills::*;
pub use skill_sources::*;

#[cfg(test)]
mod tests;
