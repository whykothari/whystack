use super::*;
use crate::staged_files::{self, Edit};
use whystack_providers::agents::connected_agents::name_of;
use whystack_providers::plugins::{local_plugins, market, read_agent};

pub struct CopyFolder(&'static str);

pub static CURSOR: CopyFolder = CopyFolder("cursor");
pub static GROK: CopyFolder = CopyFolder("grok");

fn files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    for entry in fs::read_dir(dir).map_err(|e| format!("cannot read {}: {e}", dir.display()))? {
        let path = entry.map_err(|e| e.to_string())?.path();
        let kind = fs::symlink_metadata(&path).map_err(|e| e.to_string())?.file_type();
        if kind.is_dir() {
            files(&path, out)?;
        } else if kind.is_file() {
            out.push(path);
        }
    }
    Ok(())
}

fn tool_of(id: &str) -> &str {
    id.split('@').next().unwrap_or(id)
}

impl CopyFolder {
    fn root(&self, home: &Path) -> Result<PathBuf, String> {
        local_plugins(self.0, home).ok_or_else(|| format!("{} has no plugin folder", name_of(self.0)))
    }
}

impl PluginAdapter for CopyFolder {
    fn id(&self) -> &'static str {
        self.0
    }

    fn read(&self, home: &Path, m: &Market, repo: &Path) -> Agent {
        read_agent(self.0, home, m, repo)
    }

    fn add(&self, home: &Path, id: &str) -> Result<(), String> {
        let tool = tool_of(id);
        let m = market()?;
        let source = m.dirs.get(tool).ok_or_else(|| format!("the marketplace has no folder for {tool}"))?;
        let target = self.root(home)?.join(tool);
        let mut list = Vec::new();
        files(source, &mut list)?;
        let mut edit = Edit::computer(HISTORY, &format!("added {tool} to {}", name_of(self.0)));
        for file in list {
            let text = fs::read_to_string(&file).map_err(|e| format!("cannot copy {}: {e}", file.display()))?;
            let rel = file.strip_prefix(source).map_err(|e| e.to_string())?;
            edit = edit.write(&target.join(rel), &text, 0o644);
        }
        staged_files::save(edit)
    }

    fn remove(&self, home: &Path, id: &str) -> Result<(), String> {
        let tool = tool_of(id);
        let root = self.root(home)?;
        let target = root.join(tool);
        if !target.is_dir() {
            return Ok(());
        }
        let mut list = Vec::new();
        files(&target, &mut list)?;
        let mut edit = Edit::computer(HISTORY, &format!("removed {tool} from {}", name_of(self.0)));
        for file in list {
            edit = edit.remove(&file, &root);
        }
        staged_files::save(edit)
    }

    fn set_every(&self, _home: &Path, _id: &str, on: bool) -> Result<(), String> {
        if on { Ok(()) } else { Err(format!("{} has no per-project plugins", name_of(self.0))) }
    }

    fn has_project(&self) -> bool {
        false
    }
}
