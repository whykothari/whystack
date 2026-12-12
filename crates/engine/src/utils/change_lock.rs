use super::*;

pub struct Held {
    _purge: Option<fs::File>,
    _engine: fs::File,
}

pub fn lock(state: &Path) -> Result<Held, String> {
    let purge = whystack_base::purge_lock::share(state)?;
    fs::create_dir_all(state).map_err(|e| format!("cannot make the state folder: {e}"))?;
    let file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(state.join("engine.lock"))
        .map_err(|e| format!("cannot open the engine lock: {e}"))?;
    file.lock().map_err(|e| format!("cannot take the engine lock: {e}"))?;
    Ok(Held { _purge: purge, _engine: file })
}
