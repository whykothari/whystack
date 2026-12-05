use whystack_base::json_paths;
use whystack_projects::mode_record::{self, Owned};
use whystack_projects::{git_worktrees, project};
use whystack_base::run_program::{self, Spec};
use whystack_stack::find_stack::short;
use whystack_stack::Stack;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub mod adapters;
pub mod apply;
pub mod edit;
pub mod forget;
pub mod link;
pub mod mcp_switch;
pub mod mode;
pub mod mode_steps;
pub mod modediff;
pub mod modefile;
pub mod own_plugin;
pub mod page;
pub mod plugin_switch;
pub mod plugins;
pub mod project_file;
pub mod port;
pub mod record;
pub mod undo;
pub mod unuse;
pub mod values;
pub mod view;
pub mod write;

pub use apply::*;
pub use view::View;

#[cfg(test)]
mod edit_tests;
#[cfg(test)]
mod tests;

pub struct Env {
    pub home: PathBuf,
    pub stack: Stack,
    pub state: PathBuf,
    pub workspaces: Vec<PathBuf>,
    pub added: Vec<PathBuf>,
    pub bin: Option<PathBuf>,
}

impl Env {
    pub fn load() -> Result<Env, String> {
        let root = whystack_stack::find_stack::root()?;
        let home = whystack_stack::find_stack::home().ok_or("cannot find your home folder")?;
        let list = |name: &str| {
            whystack_projects::workspace::list_file(name)
                .map(|f| project::list_paths(&f))
                .unwrap_or_default()
        };
        Ok(Env {
            home,
            stack: Stack::load(&root)?,
            state: whystack_base::whystack_folders::state_dir()?,
            workspaces: list(whystack_projects::workspace::WORKSPACES),
            added: list(whystack_projects::workspace::ADDED),
            bin: whystack_stack::find_stack::starter(),
        })
    }

    pub fn repo(&self) -> &Path {
        &self.stack.root
    }

    pub fn market(&self) -> String {
        self.stack.market["name"]
            .as_str()
            .unwrap_or("null")
            .to_string()
    }

    pub fn claude_json(&self) -> PathBuf {
        std::env::var_os("CLAUDE_CONFIG_DIR")
            .map_or_else(|| self.home.clone(), PathBuf::from)
            .join(".claude.json")
    }

    pub fn codex_home(&self) -> PathBuf {
        self.home.join(".codex/config.toml")
    }

    pub fn cursor_base(&self) -> PathBuf {
        std::env::var_os("CURSOR_DATA_DIR").map_or_else(|| self.home.join(".cursor"), PathBuf::from)
    }

    pub fn cursor_file(&self, dir: &Path) -> PathBuf {
        self.cursor_base().join(format!(
            "projects/{}/mcp-disabled.json",
            modediff::cursor_slug(&dir.display().to_string())
        ))
    }

    pub fn plugin_hashes(&self) -> PathBuf {
        self.state.join("plugins")
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Run {
        program: String,
        args: Vec<String>,
        dir: Option<PathBuf>,
        stdin: Option<String>,
    },
    Link {
        src: PathBuf,
        dst: PathBuf,
    },
    Unlink {
        path: PathBuf,
    },
    Try {
        program: String,
        args: Vec<String>,
    },
}

impl Act {
    pub fn to_json(&self) -> Value {
        match self {
            Act::Run {
                program, args, dir, ..
            } => {
                json!({ "run": program, "args": args, "dir": dir.as_ref().map(|d| d.display().to_string()) })
            }
            Act::Link { src, dst } => {
                json!({ "link": dst.display().to_string(), "to": src.display().to_string() })
            }
            Act::Unlink { path } => json!({ "unlink": path.display().to_string() }),
            Act::Try { program, args } => json!({ "try": program, "args": args }),
        }
    }

    pub fn shown(&self) -> String {
        match self {
            Act::Run { program, args, .. } => format!("run {program} {}", args.join(" ")),
            Act::Link { src, dst } => format!("link {} -> {}", short(dst), short(src)),
            Act::Unlink { path } => format!("remove the link {}", short(path)),
            Act::Try { program, args } => format!("run {program} {}", args.join(" ")),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    Say(String),
    Raw(String),
}

pub struct Trust {
    pub dir: PathBuf,
    pub files: Vec<(PathBuf, Option<String>)>,
}

pub struct Ctx {
    pub env: Env,
    pub view: View,
    pub db: Connection,
    pub acts: Vec<Act>,
    pub out: Vec<Line>,
    pub owned: BTreeMap<PathBuf, Option<Owned>>,
    pub state_files: BTreeMap<PathBuf, Option<String>>,
    pub log: Vec<(PathBuf, String, String)>,
    pub trust: Option<Trust>,
    pub project: String,
    pub kind: String,
    pub mode: Option<String>,
    pub dry: bool,
}

impl Ctx {
    pub fn new(env: Env, kind: &str, preview: bool) -> Result<Ctx, String> {
        let db = if preview {
            whystack_base::database::open_preview(&env.state)?
        } else {
            whystack_base::database::open_in(&env.state)?
        };
        Ok(Ctx {
            env,
            view: View::new()?,
            db,
            acts: Vec::new(),
            out: Vec::new(),
            owned: BTreeMap::new(),
            state_files: BTreeMap::new(),
            log: Vec::new(),
            trust: None,
            project: String::new(),
            kind: kind.to_string(),
            mode: None,
            dry: true,
        })
    }

    pub fn say(&mut self, text: impl Into<String>) {
        self.out.push(Line::Say(text.into()));
    }

    pub fn raw(&mut self, text: impl Into<String>) {
        self.out.push(Line::Raw(text.into()));
    }

    pub fn owned(&self, dir: &Path) -> Result<Option<Owned>, String> {
        match self.owned.get(dir) {
            Some(found) => Ok(found.clone()),
            None => mode_record::load(&self.db, dir)?
                .map(|row| row.open(|| record::key(&self.env.state)))
                .transpose(),
        }
    }

    pub fn set_owned(&mut self, dir: &Path, row: Option<Owned>) {
        self.owned.insert(dir.to_path_buf(), row);
    }

    pub fn state_file(&self, path: &Path) -> Option<String> {
        match self.state_files.get(path) {
            Some(found) => found.clone(),
            None => fs::read_to_string(path).ok(),
        }
    }

    pub fn log_change(&mut self, path: &Path, from: &str, text: &str) {
        self.log
            .push((path.to_path_buf(), from.to_string(), text.to_string()));
    }

    pub fn act(&mut self, act: Act) -> bool {
        self.acts.push(act);
        true
    }

    pub fn claude(&mut self, dir: Option<&Path>, args: &[&str], stdin: Option<&str>) -> bool {
        let file = self.env.claude_json();
        let Ok(copy) = self.view.at(&file) else {
            return false;
        };
        let config = copy.parent().map(Path::to_path_buf).unwrap_or_default();
        let mut spec = Spec::new("claude");
        spec.args(args).env("CLAUDE_CONFIG_DIR", &config);
        if let Some(dir) = dir {
            spec.current_dir(dir);
        }
        if let Some(text) = stdin {
            spec.input(text);
        }
        let ok = run_program::run(&spec).is_ok_and(|o| o.ok);
        if ok {
            self.acts.push(Act::Run {
                program: "claude".into(),
                args: args.iter().map(|a| a.to_string()).collect(),
                dir: dir.map(Path::to_path_buf),
                stdin: stdin.map(str::to_string),
            });
        }
        ok
    }

    pub fn read_json(&mut self, path: &Path) -> Result<Option<Value>, String> {
        let Some(text) = self.view.read(path)? else {
            return Ok(None);
        };
        let parsed = if path.extension().is_some_and(|e| e == "toml") {
            whystack_base::toml_text::parse(&text)
        } else {
            serde_json::from_str(&text).map_err(|e| e.to_string())
        };
        parsed.map(Some)
    }

    pub fn write_json(&mut self, path: &Path, value: &Value) -> Result<(), String> {
        let text = if path.extension().is_some_and(|e| e == "toml") {
            whystack_base::toml_text::to_toml(value)
        } else {
            pretty(value)
        };
        self.view.write(path, &text)
    }

    pub fn short(&self, path: &Path) -> String {
        self.env.stack.short(path)
    }
}

pub fn pretty(value: &Value) -> String {
    let mut text = serde_json::to_string_pretty(value).unwrap_or_default();
    text.push('\n');
    text
}

pub fn has(value: &Option<Value>, path: &[&str]) -> bool {
    let path: Vec<String> = path.iter().map(|s| s.to_string()).collect();
    value
        .as_ref()
        .and_then(|v| json_paths::get(v, &path))
        .is_some_and(|v| !v.is_null())
}
