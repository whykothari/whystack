use super::*;
use change_history::Entry;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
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
    _lock: fs::File,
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
        let tag = whystack_base::encryption::random_hex(8)?;
        let root = base.join(format!("whystack-plan.{}.{n}.{tag}", std::process::id()));
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&root)
            .map_err(|e| format!("cannot make a plan folder: {e}"))?;
        let lock = whystack_base::run_lock::hold(&whystack_base::run_lock::lock_in(&root))?;
        Ok(View {
            _lock: lock,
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

use whystack_base::config_text::{parse, render};
use whystack_base::file_hash::hash_of;

pub struct Write {
    pub path: PathBuf,
    pub text: Option<String>,
    pub mode: u32,
    pub entry: Entry,
}

pub fn to_write(c: &staged_files::Change) -> Result<Write, String> {
    to_write_from(c, None)
}

pub fn to_write_from(c: &staged_files::Change, before: Option<Option<String>>) -> Result<Write, String> {
    let path = c.real.clone();
    let now = fs::read_to_string(&path).ok();
    let new_v = c.new.as_deref().and_then(|n| parse(&path, n));
    let orig = match (&c.orig, &now) {
        (None, Some(n)) if now != c.new => {
            if new_v.is_none() || parse(&path, n).is_none() {
                return Err(format!("{} appeared after the plan, so whystack stopped and wrote no file. Run again", short(&path)));
            }
            Some(render(&path, &json!({})))
        }
        _ => c.orig.clone(),
    };
    let made = new_v.clone().filter(|v| orig.is_none() && v.is_object());
    let keyed = orig.as_deref().and_then(|o| parse(&path, o)).zip(new_v);
    let (text, kind, data) = match (&orig, &c.new, keyed) {
        (None, _, _) if made.is_some() => {
            let keys: Vec<Value> = json_paths::ops(&json!({}), made.as_ref().unwrap_or(&Value::Null))
                .iter()
                .map(|op| {
                    json!({ "path": op.path, "had": false, "old": Value::Null,
                        "new_had": op.value.is_some(), "new": op.value.clone().unwrap_or(Value::Null) })
                })
                .collect();
            (c.new.clone(), "keys", json!({ "keys": keys, "made": true }))
        }
        (None, _, _) => (c.new.clone(), "made", json!({})),
        (Some(old), None, _) => (None, "gone", json!({ "old": old, "mode": c.mode })),
        (Some(_), Some(new), Some((old_v, new_v))) => {
            let mut ops = json_paths::ops(&old_v, &new_v);
            for key in &c.keep {
                if !ops.iter().any(|o| o.path == *key) {
                    ops.push(json_paths::Op { path: key.clone(), value: json_paths::get(&new_v, key).cloned() });
                }
            }
            let cur = now.as_deref().and_then(|n| parse(&path, n));
            let text = match &cur {
                Some(cur) if now != orig => {
                    let merged = json_paths::apply_ops(cur, &ops);
                    if merged == *cur { now.clone().unwrap_or_default() } else { render(&path, &merged) }
                }
                _ => new.clone(),
            };
            let old_v = match before {
                Some(Some(text)) => parse(&path, &text).or(cur).unwrap_or(old_v),
                Some(None) => json!({}),
                None => cur.unwrap_or(old_v),
            };
            let keys: Vec<Value> = ops
                .iter()
                .map(|op| {
                    let found = json_paths::get(&old_v, &op.path).cloned();
                    json!({ "path": op.path, "had": found.is_some(), "old": found.unwrap_or(Value::Null),
                        "new_had": op.value.is_some(), "new": op.value.clone().unwrap_or(Value::Null) })
                })
                .collect();
            (Some(text), "keys", json!({ "keys": keys }))
        }
        (Some(old), Some(new), None) => (Some(new.clone()), "whole", json!({ "old": old })),
    };
    let entry = Entry {
        path: path.clone(),
        kind: kind.to_string(),
        old_hash: hash_of(&now),
        new_hash: hash_of(&text),
        data: Some(data),
        lost: false,
    };
    Ok(Write { path, text, mode: c.mode, entry })
}

pub fn put(w: &Write) -> Result<(), String> {
    match &w.text {
        Some(text) if fs::read_to_string(&w.path).ok().as_ref() == Some(text) => Ok(()),
        Some(text) => {
            if let Some(parent) = w.path.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("cannot make {}: {e}", short(parent)))?;
            }
            let mode = (!w.path.exists()).then_some(w.mode);
            whystack_base::safe_write::write(&w.path, text, mode).map_err(|e| format!("cannot write {}: {e}", short(&w.path)))
        }
        None => match fs::remove_file(&w.path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("cannot remove {}: {e}", short(&w.path))),
            _ => Ok(()),
        },
    }
}

#[derive(Clone, Debug)]
pub struct FileEdit {
    pub path: PathBuf,
    pub text: Option<String>,
    pub mode: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Edit {
    pub history: &'static str,
    pub project: String,
    pub note: String,
    pub files: Vec<FileEdit>,
    pub prune: Vec<PathBuf>,
}

impl Edit {
    pub fn computer(history: &'static str, note: &str) -> Edit {
        Edit { history, note: note.to_string(), ..Edit::default() }
    }

    pub fn project(history: &'static str, dir: &Path, note: &str) -> Edit {
        Edit { history, project: dir.display().to_string(), note: note.to_string(), ..Edit::default() }
    }

    pub fn write(mut self, path: &Path, text: &str, mode: u32) -> Edit {
        self.files.push(FileEdit { path: path.to_path_buf(), text: Some(text.to_string()), mode });
        self
    }

    pub fn remove(mut self, path: &Path, stop: &Path) -> Edit {
        self.files.push(FileEdit { path: path.to_path_buf(), text: None, mode: 0o644 });
        let mut dir = path.parent();
        while let Some(folder) = dir.filter(|d| *d != stop && d.starts_with(stop)) {
            self.prune.push(folder.to_path_buf());
            dir = folder.parent();
        }
        self
    }
}

pub fn run_edit<X: Default>(ctx: &mut Ctx<X>, edit: &Edit) -> Result<(), String> {
    ctx.project = edit.project.clone();
    for file in &edit.files {
        match &file.text {
            Some(text) => ctx.view.write_mode(&file.path, text, file.mode)?,
            None => ctx.view.remove(&file.path)?,
        }
        ctx.log_change(&file.path, "none", &edit.note);
    }
    for dir in &edit.prune {
        ctx.view.rmdir(dir);
    }
    Ok(())
}

impl Job for Edit {
    type State = ();

    fn kind(&self) -> &'static str {
        "edit"
    }

    fn history(&self) -> &'static str {
        self.history
    }

    fn run(&self, ctx: &mut Ctx, _applying: bool) -> Result<(bool, Vec<String>), String> {
        run_edit(ctx, self).map(|_| (true, Vec::new()))
    }
}

pub fn outcome_result(outcome: Outcome) -> Result<(), String> {
    if outcome.ok {
        return Ok(());
    }
    let said = outcome.out.iter().rev().find_map(|line| match line {
        Line::Say(text) => Some(text.clone()),
        Line::Raw(_) => None,
    });
    Err(said.unwrap_or_else(|| "whystack could not save the change".to_string()))
}

pub fn save(edit: Edit) -> Result<(), String> {
    outcome_result(apply(&edit, None))
}

pub fn set_toml_key(
    history: &'static str,
    project: Option<&Path>,
    path: &Path,
    at: [&str; 3],
    value: Option<Value>,
) -> Result<(), String> {
    let [table, name, key] = at;
    let Some(new) = whystack_providers::plugins::toml_edit(path, table, name, key, value)? else {
        return Ok(());
    };
    let note = format!("set {key} of {name} in {}", short(path));
    let edit = match project {
        Some(dir) => Edit::project(history, dir, &note),
        None => Edit::computer(history, &note),
    };
    save(edit.write(path, &new, 0o600))
}
