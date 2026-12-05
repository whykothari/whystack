use crate::run_program::Spec;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const MAX_SCRIPT: u64 = 1024 * 1024;

pub fn fetch(url: &str, dir: &Path) -> Result<(Spec, PathBuf), String> {
    let body = crate::web_request::get_text(url, MAX_SCRIPT, Duration::from_secs(60))?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let tag: String = crate::encryption::random(8)?.iter().map(|b| format!("{b:02x}")).collect();
    let file = dir.join(format!("install-{}-{tag}.sh", std::process::id()));
    crate::safe_write::write(&file, body, Some(0o600)).map_err(|e| e.to_string())?;
    let mut spec = Spec::new("/bin/bash");
    spec.arg(&file);
    Ok((spec, file))
}
