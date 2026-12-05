use whystack_stack::find_stack::short;
use std::fs;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static COUNT: AtomicU64 = AtomicU64::new(0);

pub struct Seen {
    pub real: PathBuf,
    pub orig: Option<String>,
    pub mode: Option<u32>,
}

pub struct Change {
    pub real: PathBuf,
    pub orig: Option<String>,
    pub new: Option<String>,
    pub mode: u32,
    pub keep: Vec<Vec<String>>,
}

pub struct View {
    pub root: PathBuf,
    pub seen: Vec<Seen>,
    pub rmdirs: Vec<PathBuf>,
    pub keep: Vec<(PathBuf, Vec<String>)>,
}

fn mode_of(path: &Path) -> Option<u32> {
    fs::metadata(path)
        .ok()
        .map(|m| m.permissions().mode() & 0o7777)
}

pub fn writable(dir: &Path) -> bool {
    mode_of(dir).is_some_and(|m| m & 0o200 != 0)
}

impl View {
    pub fn new() -> Result<View, String> {
        let n = COUNT.fetch_add(1, Ordering::Relaxed);
        let base = fs::canonicalize(std::env::temp_dir()).unwrap_or_else(|_| std::env::temp_dir());
        let tag: String = whystack_base::encryption::random(8)?.iter().map(|b| format!("{b:02x}")).collect();
        let root = base.join(format!("whystack-plan.{}.{n}.{tag}", std::process::id()));
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&root)
            .map_err(|e| format!("cannot make a plan folder: {e}"))?;
        Ok(View {
            root,
            seen: Vec::new(),
            rmdirs: Vec::new(),
            keep: Vec::new(),
        })
    }

    fn copy_of(&self, real: &Path) -> PathBuf {
        self.root
            .join(real.strip_prefix("/").unwrap_or(real))
    }

    pub fn at(&mut self, real: &Path) -> Result<PathBuf, String> {
        let copy = self.copy_of(real);
        if self.seen.iter().any(|s| s.real == real) {
            return Ok(copy);
        }
        let orig = if real.is_file() {
            Some(fs::read_to_string(real).map_err(|e| format!("cannot read {}: {e}", short(real)))?)
        } else {
            None
        };
        if let Some(parent) = copy.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        if let Some(text) = &orig {
            fs::write(&copy, text).map_err(|e| e.to_string())?;
            if let Some(mode) = mode_of(real) {
                let _ = fs::set_permissions(&copy, fs::Permissions::from_mode(mode));
            }
        }
        self.seen.push(Seen {
            real: real.to_path_buf(),
            mode: orig.as_ref().and_then(|_| mode_of(real)),
            orig,
        });
        Ok(copy)
    }

    pub fn read(&mut self, real: &Path) -> Result<Option<String>, String> {
        let copy = self.at(real)?;
        Ok(fs::read_to_string(copy).ok())
    }

    pub fn exists(&mut self, real: &Path) -> bool {
        self.at(real).is_ok_and(|c| c.is_file())
    }

    pub fn check_write(&self, real: &Path) -> Result<(), String> {
        let mut dir = real.parent().map(Path::to_path_buf).unwrap_or_default();
        while !dir.exists() {
            match dir.parent() {
                Some(up) => dir = up.to_path_buf(),
                None => break,
            }
        }
        if !writable(&dir) {
            return Err(format!(
                "{} is read-only, so whystack cannot write {}",
                short(&dir),
                short(real)
            ));
        }
        Ok(())
    }

    pub fn write(&mut self, real: &Path, text: &str) -> Result<(), String> {
        self.write_mode(real, text, 0o600)
    }

    pub fn write_mode(&mut self, real: &Path, text: &str, new_mode: u32) -> Result<(), String> {
        self.check_write(real)?;
        let copy = self.at(real)?;
        let mode = mode_of(&copy).unwrap_or(new_mode);
        if let Some(parent) = copy.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(&copy, text).map_err(|e| format!("cannot write {}: {e}", short(real)))?;
        let _ = fs::set_permissions(&copy, fs::Permissions::from_mode(mode));
        Ok(())
    }

    pub fn remove(&mut self, real: &Path) -> Result<(), String> {
        let copy = self.at(real)?;
        let _ = fs::remove_file(copy);
        Ok(())
    }

    pub fn keep(&mut self, real: &Path, key: Vec<String>) {
        self.keep.push((real.to_path_buf(), key));
    }

    pub fn rmdir(&mut self, real: &Path) {
        let _ = fs::remove_dir(self.copy_of(real));
        self.rmdirs.push(real.to_path_buf());
    }

    pub fn changes(&self) -> Vec<Change> {
        self.seen
            .iter()
            .filter_map(|s| {
                let copy = self.copy_of(&s.real);
                let new = fs::read_to_string(&copy).ok();
                let keep: Vec<Vec<String>> = self
                    .keep
                    .iter()
                    .filter(|(p, _)| *p == s.real)
                    .map(|(_, k)| k.clone())
                    .collect();
                if new == s.orig && keep.is_empty() {
                    return None;
                }
                Some(Change {
                    real: s.real.clone(),
                    orig: s.orig.clone(),
                    mode: mode_of(&copy).or(s.mode).unwrap_or(0o600),
                    new,
                    keep,
                })
            })
            .collect()
    }
}

impl Drop for View {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}
