mod edit_blocks;

pub use edit_blocks::*;

use crate::Stack;
use crate::stack_files::toml_json;
use serde_json::{Value, json};

pub fn hooks_from(stack: &Value, harness: &str) -> Value {
    match &stack[harness]["hooks"] {
        Value::Null => json!({}),
        hooks => json!({ "hooks": hooks }),
    }
}

impl Stack {
    pub fn stack_hooks(&self, harness: &str) -> Result<Value, String> {
        Ok(hooks_from(&toml_json(&self.stack_file())?, harness))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_only_the_hooks_of_one_harness() {
        let stack = json!({ "claude": { "hooks": { "Stop": [] }, "theme": "x" }, "codex": {} });
        assert_eq!(hooks_from(&stack, "claude"), json!({ "hooks": { "Stop": [] } }));
        assert_eq!(hooks_from(&stack, "codex"), json!({}));
    }
}
