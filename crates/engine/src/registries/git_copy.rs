use super::adapters::marketplaces::CATALOG;
use serde_json::{Value, json};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use whystack_base::run_program::{self, Spec};
use whystack_base::{run_lock, safe_write};
use whystack_stack::registry::Added;

pub fn hold_cache() -> std::sync::MutexGuard<'static, ()> {
    static CACHE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    CACHE.lock().unwrap_or_else(|e| e.into_inner())
}

pub const STAGING: &str = ".registry-clone.";
const MAX_AGE: u64 = 24 * 60 * 60;
const LIMIT: Duration = Duration::from_secs(300);
static REFRESHING: AtomicBool = AtomicBool::new(false);

#[derive(Default, Clone)]
pub struct Record {
    pub url: String,
    pub git_ref: Option<String>,
    pub commit: Option<String>,
    pub at: Option<u64>,
    pub tried: Option<u64>,
    pub error: Option<String>,
}

pub struct Staged {
    top: PathBuf,
    pub commit: String,
    _lock: File,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub fn cache_dir() -> Result<PathBuf, String> {
    Ok(whystack_base::whystack_folders::home_dir_of("cache")?.join("registries"))
}

fn record_file(name: &str) -> Result<PathBuf, String> {
    Ok(cache_dir()?.join(format!("{name}.record.json")))
}

pub fn record_of(row: &Added) -> Record {
    let value: Value = record_file(&row.name)
        .ok()
        .and_then(|f| fs::read_to_string(f).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let text = |key: &str| value[key].as_str().map(str::to_string);
    let record = Record {
        url: text("url").unwrap_or_default(),
        git_ref: text("ref"),
        commit: text("commit"),
        at: value["at"].as_u64(),
        tried: value["tried"].as_u64(),
        error: text("error"),
    };
    if record.url == row.url && record.git_ref == row.git_ref { record } else { Record::default() }
}

fn write_record(row: &Added, record: &Record) -> Result<(), String> {
    let value = json!({
        "url": row.url, "ref": row.git_ref, "commit": record.commit, "at": record.at,
        "tried": record.tried, "error": record.error,
    });
    safe_write::write(&record_file(&row.name)?, value.to_string(), None)
        .map_err(|e| format!("cannot save the registry record: {e}"))
}

pub fn copy_of(row: &Added) -> Option<PathBuf> {
    record_of(row).commit?;
    cache_dir().ok().map(|d| d.join(&row.name)).filter(|d| d.is_dir())
}

fn git(args: &[&str], dir: &Path) -> Result<String, String> {
    let out = run_program::run(
        Spec::new("git")
            .args(args)
            .current_dir(dir)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_SSH_COMMAND", "ssh -oBatchMode=yes")
            .limit(LIMIT)
            .with_stderr(),
    )
    .map_err(|e| format!("cannot run git: {e}"))?;
    if out.ok { Ok(out.stdout.trim().to_string()) } else { Err(out.stderr.trim().to_string()) }
}

pub fn tree(dir: &Path, folder: &str) -> Result<String, String> {
    git(&["rev-parse", "--verify", &format!("HEAD:{folder}")], dir)
}

pub fn trees(dir: &Path, folders: &[&str]) -> Result<Vec<String>, String> {
    let names: Vec<String> = folders.iter().map(|f| format!("HEAD:{f}")).collect();
    let args: Vec<&str> = ["rev-parse"].into_iter().chain(names.iter().map(String::as_str)).collect();
    let ids: Vec<String> = git(&args, dir)?.lines().map(str::to_string).collect();
    if ids.len() == folders.len() { Ok(ids) } else { Err("git did not name each folder of the registry".into()) }
}

pub fn stage(url: &str, git_ref: Option<&str>) -> Result<Staged, String> {
    let staged = checkout(url, git_ref, CATALOG)?;
    let icons: Vec<String> =
        super::entries(&staged.dir()).into_iter().filter_map(|e| e.icon).map(|p| format!("/{p}")).collect();
    if !icons.is_empty() {
        let args: Vec<&str> = ["sparse-checkout", "add"].into_iter().chain(icons.iter().map(String::as_str)).collect();
        if let Err(e) = git(&args, &staged.dir()) {
            run_program::log(&format!("cannot read the icons of {url}: {e}"));
        }
    }
    Ok(staged)
}

pub fn expand(dir: &Path, folders: &[&str]) -> Result<(), String> {
    let patterns: Vec<String> = folders.iter().map(|f| pattern(f)).collect();
    let args: Vec<&str> = ["sparse-checkout", "add"].into_iter().chain(patterns.iter().map(String::as_str)).collect();
    git(&args, dir).map(|_| ())
}

pub fn pattern(folder: &str) -> String {
    if folder.is_empty() { "/*".into() } else { format!("/{folder}/") }
}

pub fn checkout(url: &str, git_ref: Option<&str>, patterns: &str) -> Result<Staged, String> {
    let cache = cache_dir()?;
    fs::create_dir_all(&cache).map_err(|e| format!("cannot make {}: {e}", cache.display()))?;
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let top = cache.join(format!("{STAGING}{}{stamp}", std::process::id()));
    let dir = top.join("copy");
    fs::create_dir_all(&dir).map_err(|e| format!("cannot make {}: {e}", dir.display()))?;
    let lock = run_lock::hold(&run_lock::lock_in(&top))?;
    let mut staged = Staged { top, commit: String::new(), _lock: lock };
    git(&["init", "--quiet", "--template="], &dir)?;
    git(&["remote", "add", "origin", url], &dir)?;
    git(&["config", "core.sparseCheckout", "true"], &dir)?;
    git(&["config", "core.sparseCheckoutCone", "false"], &dir)?;
    git(&["config", "remote.origin.promisor", "true"], &dir)?;
    git(&["config", "remote.origin.partialclonefilter", "blob:none"], &dir)?;
    let sparse = dir.join(".git").join("info");
    fs::create_dir_all(&sparse).map_err(|e| format!("cannot make {}: {e}", sparse.display()))?;
    safe_write::write(&sparse.join("sparse-checkout"), patterns, None)
        .map_err(|e| format!("cannot write the sparse list: {e}"))?;
    let fetch = ["fetch", "--quiet", "--depth", "1", "--filter=blob:none", "origin", git_ref.unwrap_or("HEAD")];
    git(&fetch, &dir).map_err(|e| format!("cannot read {url}: {e}"))?;
    git(&["checkout", "--quiet", "--detach", "FETCH_HEAD"], &dir)?;
    staged.commit = git(&["rev-parse", "HEAD"], &dir)?;
    Ok(staged)
}

impl Staged {
    pub fn dir(&self) -> PathBuf {
        self.top.join("copy")
    }

    pub fn keep(self, row: &Added) -> Result<Record, String> {
        let _cache = hold_cache();
        let place = cache_dir()?.join(&row.name);
        let old = self.top.join("old");
        if place.exists() {
            fs::rename(&place, &old).map_err(|e| format!("cannot move the old copy: {e}"))?;
        }
        if let Err(e) = fs::rename(self.dir(), &place) {
            let _ = fs::rename(&old, &place);
            return Err(format!("cannot put the new copy in {}: {e}", place.display()));
        }
        let record = Record {
            url: row.url.clone(),
            git_ref: row.git_ref.clone(),
            commit: Some(self.commit.clone()),
            at: Some(now()),
            tried: Some(now()),
            error: None,
        };
        write_record(row, &record)?;
        Ok(record)
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.top);
    }
}

pub fn fetch(row: &Added) -> Result<Record, String> {
    stage(&row.url, row.git_ref.as_deref()).and_then(|new| new.keep(row)).or_else(|e| {
        write_record(row, &Record { tried: Some(now()), error: Some(e.clone()), ..record_of(row) })?;
        Err(e)
    })
}

pub fn remove_copy(name: &str) -> Result<(), String> {
    let dir = cache_dir()?.join(name);
    if dir.is_dir() {
        fs::remove_dir_all(&dir).map_err(|e| format!("cannot remove {}: {e}", dir.display()))?;
    }
    let file = record_file(name)?;
    if file.is_file() {
        fs::remove_file(&file).map_err(|e| format!("cannot remove {}: {e}", file.display()))?;
    }
    Ok(())
}

pub fn is_old(record: &Record, now: u64) -> bool {
    record.tried.or(record.at).is_none_or(|t| now.saturating_sub(t) > MAX_AGE)
}

pub fn refreshing() -> bool {
    REFRESHING.load(Ordering::SeqCst)
}

fn old_rows() -> Vec<Added> {
    super::all().unwrap_or_default().into_iter().filter(|r| is_old(&record_of(r), now())).collect()
}

pub fn refresh_old() {
    let old = old_rows();
    if old.is_empty() || REFRESHING.swap(true, Ordering::SeqCst) {
        return;
    }
    fetch_rows(&old);
}

fn fetch_rows(rows: &[Added]) {
    for row in rows {
        if let Err(e) = fetch(row) {
            run_program::log(&format!("cannot refresh the registry {}: {e}", row.name));
        }
    }
    REFRESHING.store(false, Ordering::SeqCst);
}

pub fn refresh_in_background() {
    let old = old_rows();
    if !old.is_empty() && !REFRESHING.swap(true, Ordering::SeqCst) {
        std::thread::spawn(move || fetch_rows(&old));
    }
}
