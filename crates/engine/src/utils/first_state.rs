use super::secret_values::secret_text;
use super::*;
use std::os::unix::fs::PermissionsExt;
use whystack_base::encryption;

#[derive(Clone, Debug, PartialEq)]
pub enum Was {
    Absent,
    Text(String, u32),
    Link(PathBuf),
    Moved(PathBuf),
    Own,
    Lost,
}

pub struct Row {
    pub path: PathBuf,
    pub base: Was,
    pub last: Was,
    pub folders: Vec<PathBuf>,
}

impl Was {
    pub fn to_json(&self, path: &Path, key: Option<&[u8; 32]>) -> Result<Value, String> {
        Ok(match self {
            Was::Absent => json!({}),
            Was::Text(text, mode) => {
                let data = json!({ "text": text, "mode": mode });
                match key {
                    _ if !secret_text(path, text) => data,
                    Some(key) => encryption::seal_value(key, &data)?,
                    None => json!({ "lost": true }),
                }
            }
            Was::Link(to) => json!({ "link": to.display().to_string() }),
            Was::Moved(to) => json!({ "moved": to.display().to_string() }),
            Was::Own => json!({ "own": true }),
            Was::Lost => json!({ "lost": true }),
        })
    }

    pub fn from_json(v: &Value, key: Option<&[u8; 32]>) -> Was {
        let opened;
        let v = if encryption::is_sealed(v) {
            opened = key.and_then(|key| encryption::open_value(key, v)).unwrap_or(json!({ "lost": true }));
            &opened
        } else {
            v
        };
        let mode = v["mode"].as_u64().and_then(|m| u32::try_from(m).ok()).unwrap_or(0o600);
        match (v["text"].as_str(), v["link"].as_str(), v["moved"].as_str()) {
            (Some(text), ..) => Was::Text(text.into(), mode),
            (_, Some(to), _) => Was::Link(to.into()),
            (.., Some(to)) => Was::Moved(to.into()),
            _ if v["own"] == true => Was::Own,
            _ if v["lost"] == true => Was::Lost,
            _ => Was::Absent,
        }
    }
}

pub fn look_link(path: &Path) -> Was {
    match (fs::read_link(path), fs::symlink_metadata(path)) {
        (Ok(to), _) => Was::Link(to),
        (_, Ok(_)) => Was::Own,
        _ => Was::Absent,
    }
}

pub fn look_file(path: &Path) -> Was {
    let mode = fs::metadata(path).map_or(0o600, |m| m.permissions().mode() & 0o7777);
    match fs::read_to_string(path) {
        Ok(text) => Was::Text(text, mode),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Was::Absent,
        Err(_) => Was::Lost,
    }
}

impl Row {
    pub fn is_link(&self) -> bool {
        ![&self.base, &self.last].iter().any(|w| matches!(w, Was::Text(..) | Was::Lost))
    }

    pub fn look(&self) -> Was {
        if self.is_link() { look_link(&self.path) } else { look_file(&self.path) }
    }

    pub fn back(&self, now: &Was) -> Was {
        fn text(was: &Was) -> Option<&str> {
            if let Was::Text(text, _) = was { Some(text) } else { None }
        }
        if [&self.base, &self.last, now].contains(&&Was::Lost) {
            return Was::Lost;
        }
        if *now == self.last || *now == self.base {
            return self.base.clone();
        }
        if self.is_link() {
            return now.clone();
        }
        let mode = match (&self.base, now) {
            (Was::Text(_, mode), _) | (_, Was::Text(_, mode)) => *mode,
            _ => 0o600,
        };
        user_version::text(&self.path, text(&self.base), text(&self.last), text(now))
            .map_or(Was::Absent, |text| Was::Text(text, mode))
    }
}
