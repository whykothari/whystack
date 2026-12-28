mod antigravity;
mod codec;
mod copilot;
mod cursor;
mod grok;
use super::*;

pub(super) const ALL: [Format; 4] = [antigravity::FORMAT, copilot::FORMAT, cursor::FORMAT, grok::FORMAT];

#[derive(Clone, Copy)]
enum Shape {
    Named,
    Flat(&'static str, &'static str),
    Grouped,
}

#[derive(Clone, Copy)]
pub(super) struct Format {
    pub id: &'static str,
    pub home: &'static str,
    project: &'static str,
    shape: Shape,
    events: &'static [(&'static str, &'static str)],
}

pub(super) fn canonical(agent: &str) -> &str {
    if agent == "vscode" { "copilot" } else { agent }
}

pub(super) fn get(agent: &str) -> Option<Format> {
    ALL.into_iter().find(|a| a.id == canonical(agent))
}

impl Format {
    pub fn event(self, event: &str) -> Option<&'static str> {
        self.events.iter().find(|(page, _)| *page == event).map(|(_, native)| *native)
    }

    fn page(self, event: &str) -> &str {
        self.events.iter().find(|(_, native)| *native == event).map_or(event, |(page, _)| *page)
    }

    fn path(self, dir: &Path, project: bool) -> PathBuf {
        dir.join(if project { self.project } else { self.home })
    }

    pub fn owns(self, dir: &Path, project: bool, file: &Path) -> bool {
        let path = self.path(dir, project);
        file == path
            || (path.ends_with("whystack.json")
                && path.parent() == file.parent()
                && file.extension().is_some_and(|e| e == "json"))
    }

    pub fn files(self, dir: &Path, project: bool, errors: &mut Errors) -> Vec<PathBuf> {
        let path = self.path(dir, project);
        if !path.ends_with("whystack.json") {
            return vec![path];
        }
        let mut files = vec![];
        let parent = path.parent().unwrap();
        match fs::read_dir(parent) {
            Ok(list) => {
                for entry in list {
                    match entry {
                        Ok(e) if self.owns(dir, project, &e.path()) && e.path().is_file() => files.push(e.path()),
                        Err(e) => errors.0.push(format!("{}: {e}", parent.display())),
                        _ => (),
                    }
                }
            }
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => errors.0.push(format!("{}: {e}", parent.display())),
            _ => (),
        }
        files.sort();
        files
    }
}

impl Page<'_> {
    pub(super) fn native_files(&mut self, dir: &Path, project: Option<&Path>) {
        for format in ALL {
            for path in format.files(dir, project.is_some(), &mut self.errors) {
                let doc = self.errors.read(&path);
                for (entry, place) in format.entries(&doc, &path, &mut self.errors) {
                    let source = if project.is_some() { "project" } else { "outside" };
                    let key = entry.key(source, project);
                    let item = self
                        .items
                        .entry(key.clone())
                        .or_insert_with(|| entry_item(&key, &entry, source, &path, project));
                    item["_sources"].as_array_mut().unwrap().push(place);
                    checks::record(item, format.id, &entry, "runs");
                    checks::script(item, &entry, self.home, self.stack, project, None);
                }
            }
        }
    }
}
