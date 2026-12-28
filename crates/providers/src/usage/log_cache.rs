use crate::agents::{load, save};
use crate::usage::skill_loads::LogFile;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::thread;
use whystack_base::whystack_folders::state_dir;

pub struct Entry<T> {
    pub size: u64,
    pub time: u64,
    pub offset: u64,
    pub data: T,
}

type Seen<T> = HashMap<PathBuf, Entry<T>>;

pub struct LogCache<T> {
    pub file: &'static str,
    pub version: u64,
    pub key: &'static str,
    pub to_json: fn(&T) -> Value,
    pub from_json: fn(&Value) -> Option<T>,
    pub read_log: fn(&Path, u64) -> Option<(u64, String)>,
    pub seen: Mutex<Option<Seen<T>>>,
}

impl<T: Clone + Default + Send + Sync> LogCache<T> {
    fn load(&self) -> Seen<T> {
        let saved = state_dir().ok().and_then(|dir| load(&dir.join(self.file))).unwrap_or_default();
        self.read_saved(&saved)
    }

    fn read_saved(&self, saved: &Value) -> Seen<T> {
        let files = saved["files"].as_object().filter(|_| saved["version"] == self.version);
        let entry = |e: &Value| {
            Some(Entry {
                size: e["size"].as_u64()?,
                time: e["time"].as_u64()?,
                offset: e["offset"].as_u64()?,
                data: (self.from_json)(&e[self.key])?,
            })
        };
        files.into_iter().flatten().filter_map(|(path, e)| Some((PathBuf::from(path), entry(e)?))).collect()
    }

    fn saved(&self, seen: &Seen<T>) -> Value {
        let files: Map<String, Value> = seen
            .iter()
            .map(|(path, e)| {
                let value =
                    json!({ "size": e.size, "time": e.time, "offset": e.offset, self.key: (self.to_json)(&e.data) });
                (path.to_string_lossy().into_owned(), value)
            })
            .collect();
        json!({ "version": self.version, "files": files })
    }

    fn read_changed(
        &self,
        seen: &mut Seen<T>,
        files: &[LogFile],
        resumes: impl Fn(&Entry<T>, &LogFile) -> bool,
        add: impl Fn(&mut T, &LogFile, &str) + Sync,
    ) -> bool {
        let todo: Vec<(&LogFile, u64, T)> = files
            .iter()
            .filter_map(|file| match seen.get(&file.0) {
                Some(e) if e.size == file.2 && e.time == file.3 => None,
                Some(e) if file.2 >= e.size && e.offset <= file.2 && resumes(e, file) => {
                    Some((file, e.offset, e.data.clone()))
                }
                _ => Some((file, 0, T::default())),
            })
            .collect();
        let workers = thread::available_parallelism().map_or(4, |n| n.get());
        let chunk = todo.len().div_ceil(workers).max(1);
        let read: Vec<(PathBuf, Entry<T>)> = thread::scope(|scope| {
            let read_one = |(file, from, before): &(&LogFile, u64, T)| {
                let (offset, text) = (self.read_log)(&file.0, *from)?;
                let mut data = before.clone();
                add(&mut data, file, &text);
                Some((file.0.clone(), Entry { size: file.2, time: file.3, offset, data }))
            };
            let handles: Vec<_> = todo
                .chunks(chunk)
                .map(|part| scope.spawn(move || part.iter().filter_map(read_one).collect::<Vec<_>>()))
                .collect();
            handles.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
        });
        let changed = !read.is_empty() || seen.len() != files.len();
        seen.extend(read);
        seen.retain(|path, _| files.iter().any(|f| &f.0 == path));
        changed
    }

    pub fn read(
        &self,
        files: &[LogFile],
        resumes: impl Fn(&Entry<T>, &LogFile) -> bool,
        add: impl Fn(&mut T, &LogFile, &str) + Sync,
    ) -> Vec<T> {
        let mut lock = self.seen.lock().unwrap_or_else(|p| p.into_inner());
        let seen = lock.get_or_insert_with(|| self.load());
        if self.read_changed(seen, files, resumes, add)
            && let Ok(dir) = state_dir()
        {
            let _ = save(&dir.join(self.file), &self.saved(seen).to_string());
        }
        files.iter().map(|f| seen.get(&f.0).map(|e| e.data.clone()).unwrap_or_default()).collect()
    }
}

#[cfg(test)]
mod tests;
