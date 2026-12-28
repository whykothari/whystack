use super::*;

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

pub(super) fn binary_name(value: &Value) -> Option<&str> {
    value["cmd"].as_str()?.rsplit('/').next().filter(|name| plain(name))
}

pub(super) fn command(agent: &Value) -> Option<Vec<&str>> {
    let id = agent["id"].as_str().filter(|id| valid_id(id))?;
    if AGENTS.iter().any(|p| p.acp == id && p.install != Install::None) {
        return None;
    }
    let spec = |key: &str| agent[key].as_str().filter(|s| package(s, key == "npx").is_some());
    spec("npx")
        .map(|package| vec!["npm", "install", "-g", package])
        .or_else(|| spec("uvx").map(|package| vec!["uv", "tool", "install", package]))
}
