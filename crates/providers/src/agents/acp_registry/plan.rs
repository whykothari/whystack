use super::*;

pub(super) const ROOT: &str = ".local/share/whystack/agents";
pub(super) const PLATFORM: &str = if cfg!(target_arch = "aarch64") { "darwin-aarch64" } else { "darwin-x86_64" };

fn plain(name: &str) -> bool {
    name.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
        && !name.contains("..")
        && name.bytes().all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
}

pub(super) fn package(spec: &str, npm: bool) -> Option<&str> {
    if spec.len() > 214 {
        return None;
    }
    let separator = if npm { "@" } else { "==" };
    let start = spec.strip_prefix('@').unwrap_or(spec);
    let name = match start.split_once(separator) {
        Some((_, version)) if plain(version) => &spec[..spec.len() - separator.len() - version.len()],
        Some(_) => return None,
        None => spec,
    };
    if npm && let Some(scoped) = name.strip_prefix('@') {
        let (scope, suffix) = scoped.split_once('/')?;
        return (plain(scope) && plain(suffix)).then_some(name);
    }
    plain(name).then_some(name)
}

pub(super) fn https(value: &Value) -> Option<&str> {
    let url = value.as_str()?;
    let host = url.strip_prefix("https://")?.split(['/', '?', '#']).next()?;
    (url.len() <= 2048
        && plain(host)
        && !host.contains('_')
        && url.bytes().all(|b| b.is_ascii_graphic() && !b"\\<>\"".contains(&b)))
    .then_some(url)
}

pub(super) struct Binary<'a> {
    pub url: &'a str,
    pub cmd: &'a str,
    pub sha: Option<&'a str>,
}

impl<'a> Binary<'a> {
    pub fn read(value: &'a Value) -> Option<Self> {
        let url = https(&value["archive"])?;
        let cmd = value["cmd"].as_str()?;
        let cmd = cmd.strip_prefix("./").unwrap_or(cmd);
        if cmd.len() > 512 || !cmd.split('/').all(plain) {
            return None;
        }
        let sha = match &value["sha256"] {
            Value::Null => None,
            Value::String(sum) if sum.len() == 64 && sum.bytes().all(|b| b.is_ascii_hexdigit()) => Some(sum.as_str()),
            _ => return None,
        };
        Some(Self { url, cmd, sha })
    }

    pub fn archive(&self) -> bool {
        let path = self.url.split(['?', '#']).next().unwrap_or_default().to_ascii_lowercase();
        let name = path.rsplit('/').next().unwrap_or_default();
        name.contains(".tar.") || [".zip", ".tar", ".tgz", ".txz", ".tbz2"].iter().any(|ext| name.ends_with(ext))
    }

    pub fn name(&self) -> &'a str {
        self.cmd.rsplit('/').next().unwrap_or(self.cmd)
    }

    pub fn app(&self) -> Option<&'a str> {
        self.cmd.split('/').find(|s| s.ends_with(".app"))
    }
}

pub(super) enum Way<'a> {
    Npm(&'a str),
    Binary(Binary<'a>),
    Uv(&'a str),
}

pub(super) fn way(agent: &Value) -> Option<Way<'_>> {
    let id = agent["id"].as_str().filter(|id| valid_id(id))?;
    if AGENTS.iter().any(|p| p.acp == id && p.install != Install::None) {
        return None;
    }
    let spec = |key: &str| agent[key].as_str().filter(|s| package(s, key == "npx").is_some());
    spec("npx")
        .map(Way::Npm)
        .or_else(|| Binary::read(&agent["binary"]).map(Way::Binary))
        .or_else(|| spec("uvx").map(Way::Uv))
}

pub(super) fn steps(id: &str, way: Way) -> Vec<Value> {
    let mut steps = Vec::new();
    let mut add = |title: &str, code: &str| steps.push(json!({"title": title, "code": code}));
    match way {
        Way::Npm(spec) => add("Install with npm", &format!("npm install -g {spec}")),
        Way::Uv(spec) => add("Install with uv", &format!("uv tool install {spec}")),
        Way::Binary(bin) => {
            add(if bin.archive() { "Download the archive" } else { "Download the command" }, bin.url);
            if let Some(sum) = bin.sha {
                add("Check its SHA-256 sum", sum);
            }
            let dir = format!("~/{ROOT}/{id}");
            if let Some(app) = bin.app() {
                add("Install the app in", &format!("~/Applications/{app}"));
            } else {
                if bin.archive() {
                    add("Unpack it into", &dir);
                } else {
                    add("Save the command as", &format!("{dir}/{}", bin.cmd));
                }
                add("Link the command to", &format!("~/.local/bin/{}", bin.name()));
            }
        }
    }
    steps
}
