use super::*;

pub fn search_dirs() -> Vec<PathBuf> {
    let mut dirs = runner::path_dirs();
    if let Some(h) = home() {
        dirs.push(h.join(".local/bin"));
        dirs.push(h.join(".grok/bin"));
    }
    dirs.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    dirs
}

pub fn search_path() -> std::ffi::OsString {
    std::env::join_paths(search_dirs()).unwrap_or_default()
}

pub fn find_bin(name: &str) -> Option<PathBuf> {
    runner::find_in(name, &search_dirs())
}

pub fn run_capped(spec: &mut Spec, limit: Duration) -> Result<(bool, String), String> {
    let out = runner::run(spec.limit(limit))?;
    Ok((out.ok, out.stdout))
}

pub fn run_capped_all(spec: &mut Spec, limit: Duration) -> Result<(bool, String), String> {
    let out = runner::run(spec.limit(limit).with_stderr())?;
    Ok((out.ok, out.all()))
}

pub fn version(bin: &Path) -> Option<String> {
    let (ok, text) = run_capped(Spec::new(bin).arg("--version"), Duration::from_secs(5)).ok()?;
    let line = text
        .lines()
        .find(|l| !l.trim().is_empty())?
        .trim()
        .to_string();
    (ok && line.len() <= 80).then_some(line)
}

pub fn auth(id: &str, bin: &Path) -> Value {
    crate::providers::adapters::acts(id).auth(bin)
}

pub fn checks_login(id: &str) -> bool {
    crate::providers::adapters::acts(id).checks_login()
}

pub fn install_command(id: &str) -> Option<(&'static str, Install)> {
    AGENTS
        .iter()
        .find(|a| a.id == id && a.install != Install::None)
        .map(|a| (a.name, a.install))
}
