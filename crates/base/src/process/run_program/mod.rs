use std::ffi::{OsStr, OsString};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;
use std::io::{Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Instant;

#[cfg(test)]
mod tests;

pub const DEFAULT_LIMIT: Duration = Duration::from_secs(30);

static LOG: OnceLock<fn(&str)> = OnceLock::new();

pub fn set_log(sink: fn(&str)) {
    let _ = LOG.set(sink);
}

pub fn log(line: &str) {
    if let Some(sink) = LOG.get() {
        sink(line);
    }
}

#[derive(Clone, Debug)]
pub struct Spec {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub dir: Option<PathBuf>,
    pub env: Vec<(OsString, Option<OsString>)>,
    pub stdin: Option<String>,
    pub limit: Duration,
    pub stderr: bool,
}

impl Spec {
    pub fn new(program: impl AsRef<OsStr>) -> Self {
        Spec {
            program: PathBuf::from(program.as_ref()),
            args: Vec::new(),
            dir: None,
            env: Vec::new(),
            stdin: None,
            limit: DEFAULT_LIMIT,
            stderr: false,
        }
    }

    pub fn arg(&mut self, arg: impl AsRef<OsStr>) -> &mut Self {
        self.args.push(arg.as_ref().to_os_string());
        self
    }

    pub fn args<I, S>(&mut self, args: I) -> &mut Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        self.args
            .extend(args.into_iter().map(|a| a.as_ref().to_os_string()));
        self
    }

    pub fn current_dir(&mut self, dir: impl AsRef<Path>) -> &mut Self {
        self.dir = Some(dir.as_ref().to_path_buf());
        self
    }

    pub fn env(&mut self, key: impl AsRef<OsStr>, value: impl AsRef<OsStr>) -> &mut Self {
        self.env.push((
            key.as_ref().to_os_string(),
            Some(value.as_ref().to_os_string()),
        ));
        self
    }

    pub fn env_remove(&mut self, key: impl AsRef<OsStr>) -> &mut Self {
        self.env.push((key.as_ref().to_os_string(), None));
        self
    }

    pub fn envs<I, K, V>(&mut self, vars: I) -> &mut Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: AsRef<OsStr>,
        V: AsRef<OsStr>,
    {
        for (k, v) in vars {
            self.env(k, v);
        }
        self
    }

    pub fn input(&mut self, input: impl Into<String>) -> &mut Self {
        self.stdin = Some(input.into());
        self
    }

    pub fn limit(&mut self, limit: Duration) -> &mut Self {
        self.limit = limit;
        self
    }

    pub fn with_stderr(&mut self) -> &mut Self {
        self.stderr = true;
        self
    }

    pub fn name(&self) -> String {
        self.program
            .file_name()
            .unwrap_or(self.program.as_os_str())
            .to_string_lossy()
            .into_owned()
    }
}

#[derive(Clone, Debug, Default)]
pub struct Output {
    pub ok: bool,
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

impl Output {
    pub fn all(&self) -> String {
        if self.stderr.is_empty() {
            return self.stdout.clone();
        }
        format!("{}\n{}", self.stdout, self.stderr)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    Start(String),
    Limit(Duration),
    Io(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Start(e) => write!(f, "cannot start the command: {e}"),
            Error::Limit(limit) => {
                write!(f, "the command took more than {} seconds", limit.as_secs())
            }
            Error::Io(e) => write!(f, "{e}"),
        }
    }
}

impl From<Error> for String {
    fn from(e: Error) -> String {
        e.to_string()
    }
}

pub fn find_in(name: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    dirs.iter()
        .map(|dir| dir.join(name))
        .find(|path| path.is_file())
}

pub fn path_dirs() -> Vec<PathBuf> {
    std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default()
}

pub fn find(name: &str) -> Option<PathBuf> {
    find_in(name, &path_dirs())
}

pub const PIPE_GRACE: Duration = Duration::from_secs(2);

fn base(spec: &Spec) -> Command {
    let mut command = Command::new(&spec.program);
    command.args(&spec.args);
    if let Some(dir) = &spec.dir {
        command.current_dir(dir);
    }
    for (key, value) in &spec.env {
        match value {
            Some(value) => command.env(key, value),
            None => command.env_remove(key),
        };
    }
    command
}

fn command(spec: &Spec) -> Command {
    let mut command = base(spec);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    command
}

fn log_start(spec: &Spec) {
    let first = spec
        .args
        .first()
        .map(|a| a.to_string_lossy().into_owned())
        .unwrap_or_default();
    log(&format!(
        "run {} {} ({} args)",
        spec.name(),
        first,
        spec.args.len()
    ));
}

#[cfg(unix)]
pub fn exec(spec: &Spec) -> Error {
    use std::os::unix::process::CommandExt;
    log_start(spec);
    Error::Start(format!("{}: {}", spec.name(), base(spec).exec()))
}

pub fn spawn(spec: &Spec, stdout: Stdio, stderr: Stdio) -> Result<Child, Error> {
    let stdin = if spec.stdin.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    };
    spawn_with(spec, stdin, stdout, stderr)
}

pub fn spawn_with(spec: &Spec, stdin: Stdio, stdout: Stdio, stderr: Stdio) -> Result<Child, Error> {
    log_start(spec);
    let mut command = command(spec);
    command.stdin(stdin).stdout(stdout).stderr(stderr);
    let mut child = command
        .spawn()
        .map_err(|e| Error::Start(format!("{}: {e}", spec.name())))?;
    if let Some(input) = spec.stdin.clone()
        && let Some(mut pipe) = child.stdin.take()
    {
        thread::spawn(move || {
            let _ = pipe.write_all(input.as_bytes());
        });
    }
    Ok(child)
}

fn reader(pipe: Option<Box<dyn Read + Send>>) -> mpsc::Receiver<String> {
    let (send, take) = mpsc::channel();
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut bytes);
        }
        let _ = send.send(String::from_utf8_lossy(&bytes).into_owned());
    });
    take
}

pub fn run(spec: &Spec) -> Result<Output, Error> {
    run_watched(spec, &|_| {})
}

pub fn run_watched(spec: &Spec, started: &dyn Fn(u32)) -> Result<Output, Error> {
    let err_pipe = if spec.stderr {
        Stdio::piped()
    } else {
        Stdio::null()
    };
    let mut child = spawn(spec, Stdio::piped(), err_pipe)?;
    let group = child.id();
    started(group);
    let out = reader(
        child
            .stdout
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
    );
    let err = reader(
        child
            .stderr
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
    );
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| Error::Io(e.to_string()))? {
            break Some(status);
        }
        if start.elapsed() > spec.limit {
            let _ = child.kill();
            let _ = child.wait();
            kill_group(group);
            break None;
        }
        thread::sleep(Duration::from_millis(20));
    };
    let end = Instant::now().max(start + spec.limit) + PIPE_GRACE;
    let collect = |take: mpsc::Receiver<String>| {
        take.recv_timeout(end.saturating_duration_since(Instant::now()))
            .map_err(|_| kill_group(group))
            .unwrap_or_default()
    };
    let stdout = collect(out);
    let stderr = collect(err);
    match status {
        Some(status) => Ok(Output {
            ok: status.success(),
            code: status.code(),
            stdout,
            stderr,
        }),
        None => Err(Error::Limit(spec.limit)),
    }
}

pub fn run_ok(spec: &Spec) -> Option<String> {
    run(spec).ok().filter(|o| o.ok).map(|o| o.stdout)
}

pub fn kill_group(group: u32) {
    #[cfg(unix)]
    {
        let _ = Command::new("/bin/kill")
            .args(["-KILL", "--", &format!("-{group}")])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(not(unix))]
    let _ = group;
}
