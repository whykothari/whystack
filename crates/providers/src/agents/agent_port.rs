use serde_json::{Value, json};
use std::path::Path;

#[derive(Clone, Copy, Default)]
pub struct HomeSetup {
    pub skills: Option<&'static [&'static str]>,
    pub instructions: &'static [&'static str],
    pub stack_rules: Option<&'static str>,
    pub configs: &'static [(&'static str, &'static str)],
    pub extras: &'static [&'static str],
}

pub trait AgentActs: Sync {
    fn home_setup(&self) -> HomeSetup {
        HomeSetup::default()
    }

    fn mcp_login_needs_terminal(&self) -> bool {
        false
    }

    fn checks_login(&self) -> bool {
        false
    }

    fn auth(&self, _bin: &Path) -> Value {
        json!({ "state": "unknown" })
    }
}

pub fn signed(state: Option<bool>, detail: Value) -> Value {
    match state {
        Some(true) => json!({ "state": "signed_in", "detail": detail }),
        Some(false) => json!({ "state": "signed_out" }),
        None => json!({ "state": "unknown" }),
    }
}
