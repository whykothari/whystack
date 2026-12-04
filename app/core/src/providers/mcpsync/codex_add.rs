use super::*;

pub fn codex_add(home: &Path, name: &str, server: &Server) -> Result<(), String> {
    let path = codex_config(home);
    let table = codex_table(name, server)?;
    let _lock = crate::toolplugins::config_lock();
    let old = crate::toolplugins::read_config(&path)?;
    let mut new = old.trim_end().to_string();
    if !new.is_empty() {
        new.push_str("\n\n");
    }
    new.push_str(&table);
    let parsed: toml::Table = toml::from_str(&new)
        .map_err(|e| format!("the new table would break ~/.codex/config.toml: {e}"))?;
    if !parsed
        .get("mcp_servers")
        .and_then(|t| t.get(name))
        .is_some_and(toml::Value::is_table)
    {
        return Err(format!(
            "the page could not add {name} to ~/.codex/config.toml"
        ));
    }
    let note = format!("added the MCP server {name} to Codex");
    crate::engine::edit::save(crate::engine::edit::Edit::computer(&note).write(&path, &new, 0o600))
}
