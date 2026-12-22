use crate::project::{is_sub_project, subdirs};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::fs::{self, Metadata};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, LazyLock, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use whystack_stack::find_stack::short;

const THREADS: usize = 6;

const KEEP: Duration = Duration::from_secs(600);

const NO_DATE: [&str; 3] = [".git", "node_modules", "target"];

static READ: LazyLock<Mutex<HashMap<PathBuf, (Instant, Value)>>> = LazyLock::new(Mutex::default);

fn seconds(time: SystemTime) -> Option<u64> {
    time.duration_since(UNIX_EPOCH).ok().map(|d| d.as_secs())
}

#[derive(Default)]
struct Sum {
    size: u64,
    updated: Option<u64>,
    linked: HashSet<u64>,
}

impl Sum {
    fn add(&mut self, meta: &Metadata, dated: bool) {
        if meta.nlink() == 1 || self.linked.insert(meta.ino()) {
            self.size += meta.blocks() * 512;
        }
        if dated {
            self.updated = self.updated.max(meta.modified().ok().and_then(seconds));
        }
    }

    fn facts(&self, dir: &Path) -> Value {
        let top = fs::metadata(dir).ok();
        let time = |t: std::io::Result<SystemTime>| t.ok().and_then(seconds);
        json!({
            "size": self.size,
            "created": top.as_ref().and_then(|t| time(t.created())),
            "updated": self.updated.or_else(|| top.as_ref().and_then(|t| time(t.modified()))),
        })
    }
}

struct Folder {
    path: PathBuf,
    dated: bool,
    project: Option<usize>,
}

struct Walk<'a> {
    left: Mutex<(Vec<Folder>, usize)>,
    more: Condvar,
    sums: Vec<Mutex<Sum>>,
    inner: &'a [PathBuf],
    dev: u64,
}

impl Walk<'_> {
    fn next(&self) -> Option<Folder> {
        let mut left = self.left.lock().unwrap_or_else(|p| p.into_inner());
        loop {
            if let Some(folder) = left.0.pop() {
                left.1 += 1;
                return Some(folder);
            }
            if left.1 == 0 {
                return None;
            }
            left = self.more.wait(left).unwrap_or_else(|p| p.into_inner());
        }
    }

    fn read_folder(&self, folder: &Folder) -> Vec<Folder> {
        let (mut folders, mut files) = (Vec::new(), Vec::new());
        for entry in fs::read_dir(&folder.path).into_iter().flatten().flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            let name = entry.file_name();
            if !meta.is_dir() {
                files.push((meta, folder.dated && name != ".DS_Store"));
            } else if meta.dev() == self.dev {
                let path = entry.path();
                folders.push(Folder {
                    dated: folder.dated && !NO_DATE.iter().any(|skip| name == *skip),
                    project: folder.project.or_else(|| self.inner.iter().position(|p| *p == path)),
                    path,
                });
            }
        }
        for at in std::iter::once(0).chain(folder.project.map(|p| p + 1)) {
            let mut sum = self.sums[at].lock().unwrap_or_else(|p| p.into_inner());
            files.iter().for_each(|(meta, dated)| sum.add(meta, *dated));
        }
        folders
    }

    fn work(&self) {
        while let Some(folder) = self.next() {
            let found = self.read_folder(&folder);
            let mut left = self.left.lock().unwrap_or_else(|p| p.into_inner());
            left.0.extend(found);
            left.1 -= 1;
            self.more.notify_all();
        }
    }
}

fn read(dir: &Path) -> Result<Value, String> {
    let fail = |e: std::io::Error| format!("cannot read the folder: {e}");
    let dev = fs::metadata(dir).map_err(fail)?.dev();
    fs::read_dir(dir).map_err(fail)?;
    let inner: Vec<PathBuf> = subdirs(dir).into_iter().filter(|d| is_sub_project(dir, d)).collect();
    let walk = Walk {
        left: Mutex::new((vec![Folder { path: dir.to_path_buf(), dated: true, project: None }], 0)),
        more: Condvar::new(),
        sums: (0..=inner.len()).map(|_| Mutex::default()).collect(),
        inner: &inner,
        dev,
    };
    thread::scope(|scope| {
        for _ in 0..THREADS {
            scope.spawn(|| walk.work());
        }
    });
    let facts = |at: usize, dir: &Path| walk.sums[at].lock().unwrap_or_else(|p| p.into_inner()).facts(dir);
    let mut all = facts(0, dir);
    let projects = inner.iter().enumerate().map(|(i, d)| (short(d), facts(i + 1, d)));
    all["projects"] = Value::Object(projects.collect());
    Ok(all)
}

pub fn facts_json(dir: &str) -> Result<String, String> {
    let dir = crate::workspace::allowed(dir)?;
    let kept = || READ.lock().unwrap_or_else(|p| p.into_inner());
    if let Some((at, facts)) = kept().get(&dir)
        && at.elapsed() < KEEP
    {
        return Ok(facts.to_string());
    }
    let facts = read(&dir)?;
    let mut keep = kept();
    for (inner, facts) in facts["projects"].as_object().into_iter().flatten() {
        keep.insert(crate::workspace::expand(inner)?, (Instant::now(), facts.clone()));
    }
    keep.insert(dir, (Instant::now(), facts.clone()));
    Ok(facts.to_string())
}

#[cfg(test)]
mod tests;
