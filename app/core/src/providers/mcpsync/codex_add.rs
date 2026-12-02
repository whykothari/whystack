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
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("cannot make ~/.codex: {e}"))?;
    }
    let mode = (!path.exists()).then_some(0o600);
    crate::atomic::write(&path, &new, mode)
        .map_err(|e| format!("cannot save ~/.codex/config.toml: {e}"))
}
