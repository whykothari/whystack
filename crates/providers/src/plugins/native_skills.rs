use super::*;
use crate::agents::adapters::acts;
use whystack_stack::text_checks::frontmatter;

fn roots(agent: &str, project: bool) -> &'static [&'static str] {
    match agent {
        "grok" => &[".grok/skills", ".agents/skills", ".claude/skills", ".cursor/skills"],
        "antigravity" if !project => &[".gemini/config/skills", ".agents/skills"],
        "antigravity" => &[".agents/skills"],
        "copilot" | "vscode" if project => &[".github/skills", ".agents/skills", ".claude/skills"],
        "opencode" if project => &[".opencode/skills", ".agents/skills", ".claude/skills"],
        "pi" if project => &[".pi/skills", ".agents/skills"],
        _ => acts(agent).home_setup().skills.unwrap_or_default(),
    }
}

fn folders(path: &Path) -> Vec<(String, PathBuf)> {
    let path = if path.ends_with("SKILL.md") { path.parent().unwrap_or(path) } else { path };
    if path.join("SKILL.md").is_file() {
        return path.file_name().map(|n| (n.to_string_lossy().into_owned(), path.to_owned())).into_iter().collect();
    }
    skills_in(path)
}

fn named(folder: &Path, default: String) -> String {
    let text = fs::read_to_string(folder.join("SKILL.md")).unwrap_or_default();
    let name = frontmatter(&text, "name");
    let name = name.trim().trim_matches(['"', '\'']);
    if name.is_empty() { default } else { name.to_owned() }
}

fn lists(value: &Value, names: &[&str]) -> bool {
    strings(value).any(|item| names.iter().any(|name| name.eq_ignore_ascii_case(item)))
}

struct Scan<'a> {
    agent: &'a str,
    home: &'a Path,
    dir: Option<&'a Path>,
    personal: Value,
    local: Value,
}

impl<'a> Scan<'a> {
    fn new(agent: &'a str, home: &'a Path, dir: Option<&'a Path>) -> Self {
        let personal = skill_config(agent, home, false);
        let dir = dir.filter(|d| trusts_project(agent, home, d));
        let local = dir.map(|d| skill_config(agent, d, true)).unwrap_or_default();
        Self { agent, home, dir, personal, local }
    }

    fn on_at_home(&self, names: &[&str], path: &Path) -> bool {
        let settings = &self.personal;
        match self.agent {
            "antigravity" => !lists(&settings["exclude"], names),
            "copilot" | "vscode" => !lists(&settings["disabledSkills"], names),
            "grok" => !lists(&settings["skills"]["disabled"], names),
            "opencode" => names.iter().all(|n| permission(&settings["permissions"], n) != Some(false)),
            "pi" => {
                !strings(&settings["skills"]).any(|s| pi_excludes(self.home, &self.home.join(".pi/agent"), s, path))
            }
            _ => true,
        }
    }

    fn on(&self, names: &[&str], path: &Path) -> bool {
        let home = self.on_at_home(names, path);
        let settings = &self.local;
        match (self.agent, self.dir) {
            ("antigravity", _) => home && !lists(&settings["exclude"], names),
            ("copilot" | "vscode", _) => home && !lists(&settings["disabledSkills"], names),
            ("opencode", _) => names.iter().find_map(|n| permission(&settings["permissions"], n)).unwrap_or(home),
            ("pi", Some(dir)) => {
                home && !strings(&settings["skills"]).any(|s| pi_excludes(self.home, &dir.join(".pi"), s, path))
            }
            _ => home,
        }
    }

    fn add(&self, out: &mut Vec<(String, PathBuf, bool)>, folder: &Path, exclude: &Value) {
        for (fallback, path) in folders(folder) {
            if self.agent == "grok"
                && strings(&self.personal["skills"]["ignore"])
                    .any(|s| path.starts_with(expand(self.home, self.home, s)))
            {
                continue;
            }
            let name = named(&path, fallback);
            if contains(exclude, &name) || out.iter().any(|(key, _, _)| *key == name) {
                continue;
            }
            let on = self.on(&[&name], &path);
            out.push((name, path, on));
        }
    }

    fn scan(&self, base: &Path, project: bool, settings: &Value, out: &mut Vec<(String, PathBuf, bool)>) {
        let root = match self.agent {
            "pi" if project => base.join(".pi"),
            "pi" => base.join(".pi/agent"),
            _ => base.to_owned(),
        };
        let paths = match self.agent {
            "copilot" | "vscode" if !project => &settings["skillDirectories"],
            "opencode" | "pi" => &settings["skills"],
            _ => &Value::Null,
        };
        for path in strings(paths).filter(|p| !p.starts_with(['!', '-']) && !p.is_empty()) {
            self.add(out, &expand(self.home, &root, path), &Value::Null);
        }
        let dirs = if project && matches!(self.agent, "grok" | "pi") { up_to_repo_root(base) } else { vec![base] };
        for dir in dirs {
            for folder in roots(self.agent, project) {
                if self.agent == "pi" && dir != base && *folder == ".pi/skills" {
                    continue;
                }
                if self.agent == "grok"
                    && folder
                        .split('/')
                        .next()
                        .is_some_and(|f| self.personal["compat"][f.trim_start_matches('.')]["skills"] == false)
                {
                    continue;
                }
                self.add(out, &dir.join(folder), &Value::Null);
            }
        }
        if self.agent == "grok" && !project {
            for path in strings(&settings["skills"]["paths"]) {
                self.add(out, &expand(self.home, base, path), &Value::Null);
            }
        }
        if self.agent == "antigravity" {
            for entry in settings["entries"].as_array().into_iter().flatten() {
                if let Some(path) = entry["path"].as_str() {
                    self.add(out, &expand(self.home, base, path), &entry["exclude"]);
                }
            }
        }
    }

    fn folders(&self) -> Vec<(String, PathBuf, bool)> {
        let mut out = Vec::new();
        if let Some(dir) = self.dir {
            self.scan(dir, true, &self.local, &mut out);
        }
        self.scan(self.home, false, &self.personal, &mut out);
        out
    }
}

pub fn home_skills(agent: &str, home: &Path) -> Vec<(String, PathBuf, bool)> {
    Scan::new(agent, home, None).folders()
}

pub fn skill_path(agent: &str, home: &Path, dir: &Path, name: &str) -> Option<(PathBuf, bool)> {
    let found = Scan::new(agent, home, Some(dir)).folders();
    found.into_iter().find(|(n, _, _)| n == name).map(|(_, path, on)| (path, on))
}

pub fn native_skills(agent: &str, places: &Places, plugins: Vec<Plugin>) -> Read {
    let scan = Scan::new(agent, &places.home, Some(&places.dir));
    let mut result = Read::default();
    let mut seen = HashSet::new();
    for (name, path, on) in scan.folders() {
        seen.insert(name.clone());
        if on || scan.on_at_home(&[&name], &path) {
            result.skills.push(Skill { source: places.source(&path), name, path, on });
        }
    }
    for plugin in plugins {
        for (fallback, path) in plugin_skills(&plugin.path) {
            let name = named(&path, fallback);
            let full = format!("{}:{name}", tool_of(&plugin.id));
            let names: &[&str] = match agent {
                "copilot" | "vscode" => &[&name, &full],
                "antigravity" | "grok" => &[&full],
                _ => &[&name],
            };
            if !seen.insert(names[0].to_string()) {
                continue;
            }
            let on = plugin.on && scan.on(names, &path);
            result.skills.push(Skill { source: Source::Plugin(plugin.id.clone()), name, path, on });
        }
        result.plugins.push((plugin.id, plugin.on));
    }
    result
}
