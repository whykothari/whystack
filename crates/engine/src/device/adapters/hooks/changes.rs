use super::*;
use std::io;
use whystack_base::{safe_write, toml_text};
use whystack_stack::{stack_files, text_checks::header};

#[derive(Default)]
pub(super) struct Changes(BTreeMap<PathBuf, (Option<String>, String)>);

fn read(path: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(path) {
        Ok(v) => Ok(Some(v)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

fn plain(path: &Path) -> Result<(), String> {
    if let Some(link) = path.ancestors().find(|p| p.is_symlink()) {
        return Err(format!("cannot write through link {}", link.display()));
    }
    Ok(())
}

fn backup(home: &Path, path: &Path, text: &str) -> Result<(), String> {
    let trash = home.join(".whystack/trash");
    plain(&trash)?;
    let rel = path.strip_prefix(home).or_else(|_| path.strip_prefix("/")).map_err(|_| "expected an absolute path")?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(err)?.as_nanos();
    let dir = trash.join(format!("hooks-{stamp}"));
    fs::create_dir_all(&trash).map_err(err)?;
    fs::create_dir(&dir).map_err(err)?;
    let dest = dir.join(rel);
    fs::create_dir_all(dest.parent().unwrap()).map_err(err)?;
    safe_write::write(&dest, text, Some(0o600)).map_err(err)
}

fn without_tables(text: &str, prefix: &str) -> (String, usize) {
    let (mut out, mut notes) = (String::new(), String::new());
    let (mut at, mut inside) = (None, false);
    for line in text.split_inclusive('\n') {
        if let Some(name) = header(line) {
            inside = name == prefix || name.strip_prefix(prefix).is_some_and(|rest| rest.starts_with('.'));
            if inside {
                at.get_or_insert(out.len());
            } else {
                out.push_str(&notes);
            }
            notes.clear();
        }
        if !inside {
            out.push_str(line);
        } else if line.trim_start().starts_with('#') {
            notes.push_str(line);
        } else if !line.trim().is_empty() {
            notes.clear();
        }
    }
    let at = at.unwrap_or(out.len());
    (out, at)
}

fn splice_hooks(text: &str, before: &Value, after: &mut Value) -> Option<String> {
    let mut out = text.to_owned();
    for path in [&["hooks"][..], &["claude", "hooks"], &["codex", "hooks"]] {
        let at = |doc: &Value| path.iter().fold(doc.clone(), |v, key| v[*key].clone());
        let new = at(after);
        if at(before) == new {
            continue;
        }
        let (mut rest, start) = without_tables(&out, &path.join("."));
        if new.as_object().is_some_and(serde_json::Map::is_empty) {
            let parent = path[..path.len() - 1].iter().fold(&mut *after, |v, key| &mut v[*key]);
            parent.as_object_mut()?.shift_remove("hooks");
        } else {
            let doc = path.iter().rev().fold(new, |v, key| json!({*key: v}));
            let gap = if start > 0 && !rest[..start].ends_with("\n\n") { "\n" } else { "" };
            let tail = if start < rest.len() { "\n" } else { "" };
            rest.insert_str(start, &format!("{gap}{}\n{tail}", toml_text::to_toml(&doc).trim()));
        }
        out = rest;
    }
    (toml_text::parse(&out).as_ref() == Ok(&*after)).then_some(out)
}

fn err(e: impl ToString) -> String {
    e.to_string()
}

impl Changes {
    pub fn text(&mut self, path: &Path) -> Result<&mut String, String> {
        plain(path)?;
        if !self.0.contains_key(path) {
            let before = read(path)?;
            self.0.insert(path.to_owned(), (before.clone(), before.unwrap_or_default()));
        }
        Ok(&mut self.0.get_mut(path).unwrap().1)
    }

    pub fn edit(&mut self, path: &Path, f: impl FnOnce(&mut Value) -> Result<(), String>) -> Result<(), String> {
        let text = self.text(path)?;
        let mut doc = if text.is_empty() { json!({}) } else { config_text::read(path, text)? };
        if !doc.is_object() {
            return Err("expected a configuration object".into());
        }
        let before = doc.clone();
        f(&mut doc)?;
        let kept = if config_text::is_toml(path) { splice_hooks(text, &before, &mut doc) } else { None };
        let rendered = kept.unwrap_or_else(|| config_text::render(path, &doc));
        if config_text::read(path, &rendered)? != doc {
            return Err(format!("cannot safely encode {}", path.display()));
        }
        *text = rendered;
        Ok(())
    }

    pub fn apply(mut self, home: &Path, stack: Option<&Path>, dry: bool) -> Result<Value, String> {
        self.0.retain(|_, (old, new)| old.as_ref() != Some(new));
        let mut files = vec![];
        let mut link = false;
        for (path, (before, after)) in &self.0 {
            stack_files::check_syntax(&path.to_string_lossy(), after)?;
            let relative = stack.and_then(|s| path.strip_prefix(s).ok());
            link |= relative.is_some();
            if dry {
                files.push(json!({"path":relative.unwrap_or(path),"new":before.is_none(),"before":before.as_deref().unwrap_or(""),"after":after}));
            }
        }
        if dry {
            return Ok(json!({"files":files}));
        }
        for (path, (old, _)) in &self.0 {
            if !stack.is_some_and(|s| path.starts_with(s))
                && let Some(text) = old
            {
                backup(home, path, text)?;
            }
        }
        let mut written: Vec<(&Path, &Option<String>)> = vec![];
        let mut dirs = vec![];
        let result = (|| {
            for (path, (old, new)) in &self.0 {
                if read(path)? != *old {
                    return Err(format!("{} changed, reload hooks", path.display()));
                }
                let parent = path.parent().ok_or("missing parent")?;
                let mut missing: Vec<_> = parent.ancestors().take_while(|p| !p.exists()).collect();
                missing.reverse();
                dirs.extend(missing);
                fs::create_dir_all(parent).map_err(err)?;
                safe_write::write(path, new, if old.is_none() { Some(0o600) } else { None }).map_err(err)?;
                written.push((path, old));
            }
            Ok(())
        })();
        if let Err(mut error) = result {
            for (path, old) in written.into_iter().rev() {
                let restored = match old {
                    Some(v) => safe_write::write(path, v, None),
                    None => fs::remove_file(path),
                };
                if let Err(e) = restored {
                    error.push_str(&format!("; cannot restore {}: {e}", path.display()));
                }
            }
            for dir in dirs.into_iter().rev() {
                let _ = fs::remove_dir(dir);
            }
            return Err(error);
        }
        let mut out = json!({"ok":true,"warnings":[]});
        if link {
            out["next"] = json!("Run whystack link to apply this to the agents");
        }
        Ok(out)
    }
}
