use super::*;

pub struct Env {
    pub home: PathBuf,
    pub stack: Stack,
    pub state: PathBuf,
    pub workspaces: Vec<PathBuf>,
    pub added: Vec<PathBuf>,
    pub bin: Option<PathBuf>,
}

pub struct Agents(Option<whystack_providers::agents::connected_agents::State>);

impl Agents {
    pub fn only(ids: &[String]) -> Agents {
        let (connected, seen) = (ids.to_vec(), ids.to_vec());
        Agents(Some(whystack_providers::agents::connected_agents::State { connected, seen, ..Default::default() }))
    }

    pub fn on(&self, id: &str) -> bool {
        !whystack_providers::agents::connected_agents::known(id) || self.0.as_ref().is_some_and(|s| s.usable(id))
    }

    pub fn waiting(&self, id: &str) -> bool {
        self.0.as_ref().is_some_and(|s| s.seen.iter().any(|x| x == id) && !s.connected.iter().any(|x| x == id))
    }
}

impl Env {
    pub fn load() -> Result<Env, String> {
        let root = whystack_stack::find_stack::root()?;
        let home = whystack_stack::find_stack::home().ok_or("cannot find your home folder")?;
        Ok(Env {
            home,
            stack: Stack::load(&root)?,
            state: whystack_base::whystack_folders::state_dir()?,
            workspaces: whystack_projects::workspace::real_paths(whystack_projects::workspace::WORKSPACES),
            added: whystack_projects::workspace::real_paths(whystack_projects::workspace::ADDED),
            bin: whystack_stack::find_stack::starter(),
        })
    }

    pub fn agents(&self) -> Agents {
        Agents(whystack_providers::agents::connected_agents::current_in(&self.state))
    }

    pub fn repo(&self) -> &Path {
        &self.stack.root
    }

    pub fn market(&self) -> String {
        self.stack.market["name"].as_str().unwrap_or("null").to_string()
    }

    pub fn plugin_hashes(&self) -> PathBuf {
        self.state.join("plugins")
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    Say(String),
    Raw(String),
}

pub struct Expect {
    pub path: PathBuf,
    pub at: Vec<String>,
    pub value: Option<Value>,
}

pub struct Ctx<X = ()> {
    pub expect: Vec<Expect>,
    pub env: Env,
    pub view: View,
    pub db: Connection,
    pub acts: Vec<Act>,
    pub out: Vec<Line>,
    pub state_files: BTreeMap<PathBuf, Option<String>>,
    pub log: Vec<(PathBuf, String, String)>,
    pub project: String,
    pub kind: String,
    pub mode: Option<String>,
    pub dry: bool,
    pub domain: X,
}

impl<X: Default> Ctx<X> {
    pub fn new(env: Env, kind: &str, preview: bool) -> Result<Ctx<X>, String> {
        let db = if preview {
            whystack_base::database::open_preview(&env.state)?
        } else {
            whystack_base::database::open_in(&env.state)?
        };
        Ok(Ctx {
            expect: Vec::new(),
            env,
            view: View::new()?,
            db,
            acts: Vec::new(),
            out: Vec::new(),
            state_files: BTreeMap::new(),
            log: Vec::new(),
            project: String::new(),
            kind: kind.to_string(),
            mode: None,
            dry: true,
            domain: X::default(),
        })
    }

    pub fn say(&mut self, text: impl Into<String>) {
        self.out.push(Line::Say(text.into()));
    }

    pub fn raw(&mut self, text: impl Into<String>) {
        self.out.push(Line::Raw(text.into()));
    }

    pub fn state_file(&self, path: &Path) -> Option<String> {
        match self.state_files.get(path) {
            Some(found) => found.clone(),
            None => fs::read_to_string(path).ok(),
        }
    }

    pub fn log_change(&mut self, path: &Path, from: &str, text: &str) {
        self.log.push((path.to_path_buf(), from.to_string(), text.to_string()));
    }

    pub fn act(&mut self, act: Act) -> bool {
        self.acts.push(act);
        true
    }

    pub fn read_json(&mut self, path: &Path) -> Result<Option<Value>, String> {
        let Some(text) = self.view.read(path)? else {
            return Ok(None);
        };
        config_text::read(path, &text).map(Some)
    }

    pub fn write_json(&mut self, path: &Path, value: &Value) -> Result<(), String> {
        self.view.write(path, &config_text::render(path, value))
    }

    pub fn short(&self, path: &Path) -> String {
        self.env.stack.short(path)
    }
}
