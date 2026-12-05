use std::path::PathBuf;
use std::sync::OnceLock;

pub const DEFAULT_PORT: u16 = 4747;

static PORT: OnceLock<u16> = OnceLock::new();
static ON_STACK_CHANGE: OnceLock<fn() -> Result<PathBuf, String>> = OnceLock::new();

pub fn set_port(port: u16) {
    let _ = PORT.set(port);
}

pub fn port() -> u16 {
    PORT.get().copied().unwrap_or(DEFAULT_PORT)
}

pub fn on_stack_change(hook: fn() -> Result<PathBuf, String>) {
    let _ = ON_STACK_CHANGE.set(hook);
}

pub fn stack_changed() -> Result<(), String> {
    match ON_STACK_CHANGE.get() {
        Some(hook) => hook().map(|_| ()),
        None => Ok(()),
    }
}
