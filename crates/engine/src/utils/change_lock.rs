use super::*;

pub fn lock(state: &Path) -> Result<fs::File, String> {
    fs::create_dir_all(state).map_err(|e| format!("cannot make the state folder: {e}"))?;
    let file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(state.join("engine.lock"))
        .map_err(|e| format!("cannot open the engine lock: {e}"))?;
    file.lock().map_err(|e| format!("cannot take the engine lock: {e}"))?;
    Ok(file)
}
