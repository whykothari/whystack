use crate::*;

pub mod adapters;
pub mod computer_setup;
pub mod device_state;
pub mod link_stack;
pub mod own_plugin;
pub mod restore;

pub use device_state::DeviceState;
pub use link_stack::Link;
pub use restore::Restore;

pub type Ctx = crate::utils::run_context::Ctx<DeviceState>;

pub const HISTORY: &str = "device_history";
