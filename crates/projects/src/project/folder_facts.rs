use crate::project::{is_sub_project, subdirs};
use crate::workspace::{added, allowed, expand, hidden, list_text, projects_in, saved as workspaces, write_list};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, Metadata};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, LazyLock, Mutex, MutexGuard};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};
use whystack_stack::find_stack::short;

const THREADS: usize = 6;

const KEEP: u64 = 600;

const FACTS: &str = "project-facts.json";

const NO_DATE: [&str; 3] = [".git", "node_modules", "target"];

static READ: LazyLock<Mutex<HashMap<PathBuf, Value>>> = LazyLock::new(|| Mutex::new(saved()));

static READING: Mutex<()> = Mutex::new(());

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

fn now() -> u64 {
    seconds(SystemTime::now()).unwrap_or(0)
}

fn saved() -> HashMap<PathBuf, Value> {
    let text = list_text(FACTS).unwrap_or_default();
    let all: HashMap<String, Value> = serde_json::from_str(&text).unwrap_or_default();
    all.into_iter().filter_map(|(dir, facts)| Some((expand(&dir).ok()?, facts))).collect()
}

fn kept() -> MutexGuard<'static, HashMap<PathBuf, Value>> {
    READ.lock().unwrap_or_else(|p| p.into_inner())
}

fn is_fresh(facts: &Value) -> bool {
    facts["read"].as_u64().is_some_and(|at| now().saturating_sub(at) < KEEP)
}

fn keep(dir: &Path, facts: &Value) -> Result<(), String> {
    let at = now();
    let stamp = |facts: &Value| {
        let mut facts = facts.clone();
        facts["read"] = json!(at);
        facts.as_object_mut().map(|f| f.remove("projects"));
        facts
    };
    let mut all = kept();
    all.retain(|dir, _| dir.is_dir());
    all.insert(dir.to_path_buf(), stamp(facts));
    for (inner, facts) in facts["projects"].as_object().into_iter().flatten() {
        all.insert(expand(inner)?, stamp(facts));
    }
    let text: BTreeMap<String, &Value> = all.iter().map(|(dir, facts)| (short(dir), facts)).collect();
    write_list(FACTS, &json!(text).to_string())
}

pub fn known_facts(dir: &Path) -> Value {
    if let Some(facts) = kept().get(dir) {
        let mut facts = facts.clone();
        facts["fresh"] = json!(is_fresh(&facts));
        return facts;
    }
    let created = fs::metadata(dir).and_then(|m| m.created()).ok().and_then(seconds);
    json!({"created": created, "fresh": false})
}

fn facts_of(dir: &Path) -> Result<Value, String> {
    let _one = READING.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(facts) = kept().get(dir).filter(|f| is_fresh(f)) {
        return Ok(facts.clone());
    }
    let facts = read(dir)?;
    keep(dir, &facts)?;
    Ok(facts)
}

pub fn facts_json(dir: &str) -> Result<String, String> {
    Ok(facts_of(&allowed(dir)?)?.to_string())
}

pub fn read_missing() {
    let hidden = hidden().unwrap_or_default();
    let listed = workspaces().unwrap_or_default().iter().flat_map(|w| projects_in(w, &hidden)).collect::<Vec<_>>();
    let listed = listed.iter().filter_map(|p| expand(p["dir"].as_str()?).ok());
    for dir in listed.chain(added().unwrap_or_default()) {
        let missing = !kept().contains_key(&dir);
        if missing && let Err(error) = facts_of(&dir) {
            eprintln!("whystack-ui: cannot read the size of {}: {error}", short(&dir));
        }
    }
}

#[cfg(test)]
mod tests;
