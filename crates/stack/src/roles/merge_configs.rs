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

impl Stack {
    pub fn role_config(&self, name: &str, project: Option<&Path>) -> Result<Value, String> {
        let file = self
            .config_of(name)
            .ok_or_else(|| format!("no config named {name} in roles/*/config"))?;
        let role = Stack::role_of(&file);
        let mut files = Vec::new();
        let core = self.root.join("roles/core/config/core.toml");
        if core.is_file() {
            files.push(core);
        }
        files.push(self.root.join(format!("roles/{role}/config/{role}.toml")));
        files.push(file);
        if let Some(project) = project.filter(|p| p.is_file()) {
            files.push(project.to_path_buf());
        }
        let mut config = Map::new();
        for path in files {
            if let Value::Object(table) = toml_json(&path)? {
                merge_tables(&mut config, &table);
            }
        }
        config.shift_remove("mode");
        config.insert("role".into(), Value::String(role));
        Ok(Value::Object(config))
    }

    pub fn role_mcp(&self, role: &str, tools: Option<&[String]>) -> Result<Value, String> {
        let mut files = vec![
            self.root.join("roles/core/mcp.json"),
            self.root.join(format!("roles/{role}/mcp.json")),
        ];
        let own;
        let tools = match tools {
            Some(t) => t,
            None => {
                own = self.role_tools(&[role.to_string()]);
                &own
            }
        };
        for tool in tools {
            files.push(self.root.join(format!("tools/{tool}/mcp.json")));
        }
        let mut servers = Map::new();
        for file in files {
            if let Value::Object(found) = read_json(&file)?["mcpServers"].clone() {
                servers.extend(found);
            }
        }
        Ok(Value::Object(servers))
    }

    pub fn role_pick(
        &self,
        name: &str,
        config: &Value,
        project: Option<&Path>,
    ) -> Result<Value, String> {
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
        let servers = self.role_mcp("core", Some(&[]))?;
        let offer = toml_json(&self.root.join(format!("roles/{role}/config/{role}.toml")))?;
        let offer = strings(&offer["plugins"]);
        let chosen = match config.get("plugins") {
            Some(list) => strings(list),
            None => offer.clone(),
        };
        let mut all: BTreeSet<String> = plugins.iter().map(|p| format!("{p}@{market}")).collect();
        all.extend(chosen.iter().cloned());
        let off: Vec<String> = offer
            .iter()
            .filter(|p| !chosen.contains(p))
            .cloned()
            .collect();
        let mcp = match config.get("mcp") {
            Some(list) => {
                let keep = strings(list);
                Value::Object(
                    servers
                        .as_object()
                        .into_iter()
                        .flatten()
                        .filter(|(k, _)| keep.contains(k))
                        .map(|(k, v)| (k.clone(), v.clone()))
                        .collect(),
                )
            }
            None => servers,
        };
        Ok(json!({ "role": role, "plugins": all, "offPlugins": off, "mcp": mcp }))
    }
}
