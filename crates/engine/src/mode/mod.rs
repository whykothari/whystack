use crate::*;

pub mod adapters;
pub mod allow_domain;
pub mod forget_worktrees;
pub mod mode_diff;
pub mod mode_file;
pub mod mode_page;
pub mod mode_state;
pub mod mode_steps;
pub mod mode_values;
pub mod project_files;
pub mod project_list;
pub mod project_modes;
pub mod stop_mode;
pub mod use_mode;
#[cfg(test)]
mod tests;

pub use allow_domain::{Allow, allow};
pub use forget_worktrees::Forget;
pub use mode_state::{ModeState, Trust};
pub use project_modes::ProjectMode;
pub use use_mode::*;

pub const HISTORY: &str = "mode_history";

pub type Ctx = crate::utils::run_context::Ctx<ModeState>;
