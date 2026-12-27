use super::*;
use std::collections::HashSet;
use whystack_projects::files::looks_secret;

const MAX_FILES: usize = 6000;
const SKIP: [&str; 4] = [".git", ".DS_Store", "node_modules", "__pycache__"];
const SHARED: &str = ".agents";

struct Walk<'a> {
    home: &'a Path,
    seen: HashSet<PathBuf>,
    found: Vec<Value>,
}

impl Walk<'_> {
    fn add(&mut self, path: &Path, kind: &str) {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if self.found.len() >= MAX_FILES || SKIP.contains(&name.as_ref()) || looks_secret(&name) {
            return;
        }
        let (Ok(real), Ok(rel)) = (path.canonicalize(), path.strip_prefix(self.home)) else { return };
        if !real.starts_with(self.home) || !self.seen.insert(real.clone()) {
            return;
        }
        if real.is_dir() {
            let mut inside: Vec<PathBuf> =
                fs::read_dir(path).into_iter().flatten().flatten().map(|e| e.path()).collect();
            inside.sort();
            inside.iter().for_each(|path| self.add(path, kind));
        } else if real.is_file() {
            let shown = format!("~/{}", rel.display());
            self.found.push(json!({ "id": shown, "path": shown, "agent": null, "kind": kind, "link": null }));
        }
    }
}

pub fn all(agents: &[&str], home: &Path, stack: Option<&Path>) -> Vec<Value> {
    let home = &home.canonicalize().unwrap_or_else(|_| home.to_path_buf());
    let known = agent_setup::files(agents, home);
    let full = |file: &Value| home.join(file["path"].as_str().unwrap_or_default().trim_start_matches("~/"));
    let own = known.iter().map(full).filter(|path| !path.is_symlink()).collect();
    let mut walk = Walk { home, seen: own, found: Vec::new() };
    if let Some(stack) = stack.and_then(|s| s.canonicalize().ok()) {
        walk.add(&stack, "stack");
    }
    walk.add(&home.join(SHARED), "setup");
    for agent in agents {
        let setup = acts(agent).home_setup();
        for path in setup.skills.unwrap_or_default().iter().chain(setup.extras) {
            walk.add(&home.join(path), "setup");
        }
    }
    known.into_iter().chain(walk.found).collect()
}
