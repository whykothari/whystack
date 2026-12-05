use crate::stack_files::{names_in, read_json};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

pub struct Stack {
    pub root: PathBuf,
    pub market: Value,
}

impl Stack {
    pub fn load(root: &Path) -> Result<Stack, String> {
        let market =
            read_json(&root.join(".claude-plugin/marketplace.json")).unwrap_or(Value::Null);
        Ok(Stack {
            root: root.to_path_buf(),
            market,
        })
    }

    pub fn plugins(&self) -> Vec<&Map<String, Value>> {
        self.market["plugins"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_object)
            .collect()
    }

    pub fn roles(&self) -> Vec<String> {
        names_in(&self.root.join("roles"))
    }

    pub fn tools(&self) -> Vec<String> {
        names_in(&self.root.join("tools"))
    }

    pub fn short(&self, path: &Path) -> String {
        if let Ok(rest) = path.strip_prefix(&self.root) {
            return rest.display().to_string();
        }
        crate::find_stack::short(path)
    }

    pub fn summary(&self) -> Value {
        json!({ "roles": self.roles(), "tools": self.tools() })
    }
}
