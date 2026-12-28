use super::*;
use crate::agents::{find_bin, run_capped, search_dirs, search_path};
use std::collections::HashSet;
use whystack_base::run_program::{Spec, find_in};

pub(super) struct Scan {
    pub home: PathBuf,
    pub npm: Option<PathBuf>,
    pub dirs: Vec<PathBuf>,
}

fn npm_root() -> Option<PathBuf> {
    let mut spec = Spec::new(find_bin("npm")?);
    spec.args(["root", "-g"]).env("PATH", search_path());
    let (ok, out) = run_capped(&mut spec, Duration::from_secs(5)).ok()?;
    let path = PathBuf::from(out.trim());
    (ok && path.is_absolute()).then_some(path)
}

fn commands(agent: &Value) -> Vec<&str> {
    let mut names = Vec::new();
    if let Some(bin) = Binary::read(&agent["binary"]) {
        names.push(bin.name());
    }
    for key in ["npx", "uvx"] {
        if let Some(spec) = agent[key].as_str()
            && let Some(name) = package(spec, key == "npx")
        {
            names.push(name.rsplit('/').next().unwrap_or(name));
        }
    }
    if let Some(id) = agent["id"].as_str().filter(|s| valid_id(s)) {
        names.push(id);
    }
    names
}

impl Scan {
    pub fn new() -> Result<Self, String> {
        Ok(Self { home: home().ok_or("cannot find your home folder")?, npm: npm_root(), dirs: search_dirs() })
    }

    pub fn locate(&self, agent: &Value) -> Option<(PathBuf, Option<String>)> {
        let id = agent["id"].as_str().filter(|s| valid_id(s))?;
        let npm = self.npm.as_ref().and_then(|root| {
            let name = package(agent["npx"].as_str()?, true)?;
            let dir = root.join(name);
            if !dir.is_dir() {
                return None;
            }
            let version = load(&dir.join("package.json")).and_then(|data| data["version"].as_str().map(str::to_string));
            Some((dir, version))
        });
        let version = npm.as_ref().and_then(|(_, v)| v.clone());
        let root = self.home.join(ROOT).join(id);
        if let Some(bin) = Binary::read(&agent["binary"]) {
            let path = root.join(bin.cmd);
            if path.is_file() {
                return Some((path, version));
            }
            if let Some(app) = bin.app() {
                let path = self.home.join("Applications").join(app);
                if path.is_dir() {
                    return Some((path, version));
                }
            }
        }
        if let Some(provider) = AGENTS.iter().find(|p| p.acp == id)
            && let Some(path) = provider.bins.iter().find_map(|b| find_in(b, &self.dirs))
        {
            return Some((path, version));
        }
        for cmd in commands(agent) {
            let local = root.join(cmd);
            if local.is_file() {
                return Some((local, version));
            }
            if let Some(path) = find_in(cmd, &self.dirs) {
                return Some((path, version));
            }
        }
        npm
    }

    pub fn rows(&self, agents: &[Value]) -> Vec<Value> {
        let mut paths = HashSet::new();
        agents
            .iter()
            .filter_map(|agent| {
                if !agent["provider"].is_null()
                    || commands(agent).iter().any(|name| AGENTS.iter().any(|p| p.bins.contains(name)))
                {
                    return None;
                }
                let (path, version) = self.locate(agent)?;
                if !paths.insert(path.canonicalize().unwrap_or_else(|_| path.clone())) {
                    return None;
                }
                let id = agent["id"].as_str()?;
                Some(json!({
                    "id": format!("acp-{id}"), "company": agent["company"], "name": agent["name"],
                    "kind": "registry", "path": short(&path), "version": version, "acp": id,
                    "site": agent["website"], "status": "ready",
                }))
            })
            .collect()
    }
}

pub(crate) fn found_rows() -> Vec<Value> {
    let Some(saved) = saved() else {
        std::thread::spawn(|| registry(None));
        return Vec::new();
    };
    let Some(agents) = saved["agents"].as_array() else { return Vec::new() };
    Scan::new().map(|scan| scan.rows(agents)).unwrap_or_default()
}
