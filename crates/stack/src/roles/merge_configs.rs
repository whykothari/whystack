use crate::Stack;
use crate::stack_files::{read_json, strings, toml_json};
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;
use std::path::Path;

pub fn merge_tables(into: &mut Map<String, Value>, from: &Map<String, Value>) {
    for (key, value) in from {
        match (into.get_mut(key), value) {
            (Some(Value::Object(old)), Value::Object(new)) => merge_tables(old, new),
            _ => {
                into.insert(key.clone(), value.clone());
            }
        }
    }
}

fn union_lists(into: &Map<String, Value>, new: &mut Map<String, Value>) {
    for key in ["inherit", "skills", "mcp"] {
        if let (Some(Value::Array(old)), Some(Value::Array(add))) = (into.get(key), new.get(key)) {
            let mut list = old.clone();
            list.extend(add.iter().filter(|n| !old.contains(n)).cloned());
            new.insert(key.to_string(), Value::Array(list));
        }
    }
}

impl Stack {
    pub fn role_config(&self, name: &str, project: Option<&Path>) -> Result<Value, String> {
        let file = self.config_of(name).ok_or_else(|| format!("no mode named {name} in roles/*/{name}/{name}.toml"))?;
        let role = Stack::role_of(&file);
        let mut files = Vec::new();
        if let Some(core) = self.config_of("core").filter(|c| *c != file) {
            files.push(core);
        }
        files.push(file);
        if let Some(project) = project.filter(|p| p.is_file()) {
            files.push(project.to_path_buf());
        }
        let mut config = Map::new();
        for path in files {
            if let Value::Object(mut table) = toml_json(&path)? {
                union_lists(&config, &mut table);
                merge_tables(&mut config, &table);
            }
        }
        config.shift_remove("mode");
        config.insert("role".into(), Value::String(role));
        Ok(Value::Object(config))
    }

    pub fn registry_servers(&self, names: &[String]) -> Result<Value, String> {
        let mut servers = Map::new();
        for name in names.iter().filter(|n| crate::registry::safe(n)) {
            let file = self.root.join(crate::registry::MCP).join(format!("{name}.json"));
            if !file.is_file() {
                continue;
            }
            if let Value::Object(found) = read_json(&file)?["mcpServers"].clone() {
                servers.extend(found);
            }
        }
        Ok(Value::Object(servers))
    }

    pub fn role_pick(&self, name: &str, config: &Value, project: Option<&Path>) -> Result<Value, String> {
        let role = config["role"].as_str().unwrap_or_default().to_string();
        let mut plugins = self.mode_plugins(name)?;
        if let Some(project) = project.filter(|p| p.is_file()) {
            for entry in strings(&toml_json(project)?["inherit"]) {
                if self.config_of(&entry).is_some() {
                    plugins.extend(self.mode_plugins(&entry)?);
                } else {
                    plugins.push(entry);
                }
            }
            let mut seen = BTreeSet::new();
            plugins.retain(|p| !p.is_empty() && seen.insert(p.clone()));
        }
        let market = self.market["name"].as_str().unwrap_or("null").to_string();
        let offer = match self.config_of(&role) {
            Some(file) => strings(&toml_json(&file)?["plugins"]),
            None => Vec::new(),
        };
        let chosen = strings(&config["plugins"]);
        let mut all: BTreeSet<String> = plugins.iter().map(|p| format!("{p}@{market}")).collect();
        all.extend(chosen.iter().cloned());
        let off: Vec<String> = offer.iter().filter(|p| !chosen.contains(p)).cloned().collect();
        let mcp = self.registry_servers(&strings(&config["mcp"]))?;
        Ok(json!({ "role": role, "plugins": all, "offPlugins": off, "mcp": mcp }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_up_the_lists_and_replaces_the_rest() {
        let mut config = Map::new();
        let mut core = json!({ "skills": ["a"], "mcp": ["s"], "x": 1 }).as_object().cloned().unwrap();
        union_lists(&config, &mut core);
        merge_tables(&mut config, &core);
        let mut mode = json!({ "skills": ["b", "a"], "plugins": ["p@m"], "x": 2 }).as_object().cloned().unwrap();
        union_lists(&config, &mut mode);
        merge_tables(&mut config, &mode);
        assert_eq!(config["skills"], json!(["a", "b"]));
        assert_eq!(config["mcp"], json!(["s"]));
        assert_eq!(config["x"], json!(2));
    }
}
