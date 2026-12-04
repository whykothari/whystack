use serde_json::{Value, json};
use std::path::Path;

pub trait AgentActs: Sync {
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
