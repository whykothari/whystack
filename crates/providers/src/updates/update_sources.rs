use super::*;

pub const QUERY_LIMIT: Duration = Duration::from_secs(20);
pub const CHECK_LIMIT: Duration = Duration::from_secs(60);
pub const UPDATE_LIMIT: Duration = Duration::from_secs(20 * 60);
pub const TAIL_CHARS: usize = 2000;

#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Formula(String),
    Cask(String),
    Npm(PathBuf, String),
    ClaudeNative,
    MuseLauncher,
    CursorNative,
    SelfCli(&'static str),
    System,
    SelfApp,
    SiteCask(String),
    Unknown,
}

pub const CHANGELOGS: [(&str, &str); 16] = [
    (
        "claude",
        "https://github.com/anthropics/claude-code/blob/main/CHANGELOG.md",
    ),
    (
        "codex",
        "https://learn.chatgpt.com/docs/changelog?type=codex-cli",
    ),
    (
        "Codex.app",
        "https://learn.chatgpt.com/docs/changelog?type=codex-app",
    ),
    (
        "ChatGPT.app",
        "https://learn.chatgpt.com/docs/changelog?type=codex-app",
    ),
    ("antigravity", "https://antigravity.google/docs/changelog"),
    (
        "Antigravity.app",
        "https://antigravity.google/docs/changelog",
    ),
    ("cursor", "https://cursor.com/changelog"),
    ("Cursor.app", "https://cursor.com/changelog"),
    ("vscode", "https://code.visualstudio.com/updates"),
    (
        "Visual Studio Code.app",
        "https://code.visualstudio.com/updates",
    ),
    ("copilot", "https://github.com/github/copilot-cli/releases"),
    ("opencode", "https://opencode.ai/changelog"),
    ("muse", "https://dev.meta.ai/docs/muse-code/changelog"),
    (
        "Claude.app",
        "https://support.claude.com/en/articles/12138966-release-notes",
    ),
    ("grok", "https://x.ai/changelog/build"),
    ("Grok Bot.app", "https://x.ai/changelog/bot"),
];

pub fn changelog(item: &Item) -> Option<&'static str> {
    let key = if item.kind == "app" {
        item.path.file_name()?.to_string_lossy().into_owned()
    } else {
        item.id.clone()
    };
    CHANGELOGS
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, url)| *url)
}

pub fn cli_version(bin: &Path) -> Option<String> {
    version_word(&crate::agents::version(bin)?)
}

pub fn version_word(line: &str) -> Option<String> {
    line.split_whitespace()
        .map(|w| {
            w.trim_start_matches('v')
                .trim_end_matches(|c: char| !c.is_ascii_alphanumeric())
        })
        .find(|w| w.starts_with(|c: char| c.is_ascii_digit()) && w.contains('.'))
        .map(str::to_string)
}

pub const APP_SITE: [(&str, &str); 2] = [
    ("claude", "https://claude.com/download"),
    ("cursor", "https://cursor.com/download"),
];

pub fn site(item: &Item) -> Option<&'static str> {
    let id = item.id.split("-app").next().unwrap_or(&item.id);
    if item.kind == "app"
        && let Some((_, page)) = APP_SITE.iter().find(|(p, _)| *p == id)
    {
        return Some(page);
    }
    AGENTS
        .iter()
        .find(|p| p.id == id)
        .map(|p| p.site)
        .filter(|s| !s.is_empty())
}

pub struct Item {
    pub id: String,
    pub name: String,
    pub kind: &'static str,
    pub path: PathBuf,
    pub source: Source,
    pub with_cli: bool,
}

pub fn source_of(real: &Path, home: &Path) -> Source {
    let text = real.to_string_lossy();
    let after = |marker: &str| {
        text.split_once(marker)
            .map(|(before, rest)| (before.to_string(), rest.to_string()))
    };
    if let Some((_, rest)) = after("/Cellar/") {
        return Source::Formula(rest.split('/').next().unwrap_or("").to_string());
    }
    if let Some((_, rest)) = after("/Caskroom/") {
        return Source::Cask(rest.split('/').next().unwrap_or("").to_string());
    }
    if let Some((prefix, rest)) = after("/lib/node_modules/") {
        let mut parts = rest.split('/');
        let first = parts.next().unwrap_or("");
        let name = if first.starts_with('@') {
            format!("{first}/{}", parts.next().unwrap_or(""))
        } else {
            first.to_string()
        };
        return Source::Npm(PathBuf::from(prefix), name);
    }
    if real.starts_with(home.join(".local/share/claude")) {
        return Source::ClaudeNative;
    }
    if real.starts_with(home.join(".local/share/cursor-agent")) {
        return Source::CursorNative;
    }
    if real.starts_with("/usr/bin") || real.starts_with("/System") || real.starts_with("/bin") {
        return Source::System;
    }
    Source::Unknown
}

pub fn muse_launcher(real: &Path) -> bool {
    let small = fs::metadata(real).is_ok_and(|m| m.len() <= 128 * 1024);
    small
        && fs::read(real).is_ok_and(|bytes| {
            let text = String::from_utf8_lossy(&bytes);
            text.contains("muse-code/launcher-") && text.contains("MUSE_SYNC_UPDATE")
        })
}

pub const MUSE_UPDATE_ENV: [(&str, &str); 3] = [
    ("MUSE_NO_AUTO_UPDATE", "0"),
    ("MUSE_SYNC_UPDATE", "1"),
    ("MUSE_UPDATE_INTERVAL_SECONDS", "0"),
];
pub const SELF_UPDATE: [(&str, &str, &str); 3] = [
    ("antigravity", "update", "antigravity.google"),
    ("grok", "update", "api.x.ai"),
    ("opencode", "upgrade", "opencode.ai"),
];

pub fn has_marker(path: &Path, marker: &str) -> bool {
    let Ok(file) = fs::File::open(path) else {
        return false;
    };
    let mut input = std::io::BufReader::with_capacity(1 << 20, file);
    let mut tail: Vec<u8> = Vec::new();
    loop {
        let Ok(chunk) = std::io::BufRead::fill_buf(&mut input) else {
            return false;
        };
        if chunk.is_empty() {
            return false;
        }
        let read = chunk.len();
        tail.extend_from_slice(chunk);
        std::io::BufRead::consume(&mut input, read);
        if tail.windows(marker.len()).any(|w| w == marker.as_bytes()) {
            return true;
        }
        let keep = tail.len().saturating_sub(marker.len());
        tail.drain(..keep);
    }
}

pub const CLI_CASKS: [(&str, &str); 2] =
    [("antigravity", "antigravity-cli"), ("cursor", "cursor-cli")];

pub fn cli_cask(item: &Item) -> Option<&'static str> {
    if !matches!(item.source, Source::CursorNative | Source::SelfCli(_)) {
        return None;
    }
    CLI_CASKS
        .iter()
        .find(|(id, _)| *id == item.id)
        .map(|(_, cask)| *cask)
}

pub const MUSE_CHANNEL: &str = "https://api.meta.ai/muse-code/channels/muse-stable";

pub fn muse_version(text: &str) -> Option<String> {
    text.split_whitespace()
        .map(|w| w.trim_start_matches('v'))
        .find(|w| {
            w.split_once("-R").is_some_and(|(v, r)| {
                v.split('.').count() == 3
                    && v.split('.').all(|n| n.parse::<u64>().is_ok())
                    && r.split('.').all(|n| n.parse::<u64>().is_ok())
            })
        })
        .map(str::to_string)
}

pub fn muse_installed(path: &Path) -> Option<String> {
    let mut c = Spec::new(path);
    c.arg("--version").env("MUSE_NO_AUTO_UPDATE", "1");
    let (ok, text) = run_capped(&mut c, QUERY_LIMIT).ok()?;
    if ok { muse_version(&text) } else { None }
}

pub fn muse_latest() -> Option<String> {
    let body = whystack_base::web_request::get_text(MUSE_CHANNEL, 65_536, Duration::from_secs(10)).ok()?;
    let manifest: Value = serde_json::from_str(&body).ok()?;
    muse_version(manifest["version"].as_str()?)
}

pub fn items(home: &Path, casks: &CaskApps) -> Vec<Item> {
    let mut list: Vec<Item> = Vec::new();
    let mut add = |id: String, name: String, kind: &'static str, path: PathBuf| {
        let real = fs::canonicalize(&path).unwrap_or(path);
        if list.iter().any(|i| i.path == real) {
            return;
        }
        let source = if kind == "app" {
            let file = real
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            casks
                .get(&file)
                .map_or(Source::SelfApp, |apps| cask_source(apps, bundle_id(&real).as_deref()))
        } else if id == "muse" && muse_launcher(&real) {
            Source::MuseLauncher
        } else {
            match source_of(&real, home) {
                Source::Unknown => SELF_UPDATE
                    .iter()
                    .find(|(p, _, marker)| *p == id && has_marker(&real, marker))
                    .map_or(Source::Unknown, |(_, arg, _)| Source::SelfCli(arg)),
                source => source,
            }
        };
        list.push(Item {
            id,
            name,
            kind,
            path: real,
            source,
            with_cli: false,
        });
    };
    for p in &AGENTS {
        if let Some(bin) = p.bins.iter().find_map(|b| find_bin(b)) {
            add(p.id.to_string(), p.name.to_string(), "cli", bin);
        }
        let apps = p.apps.iter().filter_map(|a| app_path(&[a]));
        for (n, app) in apps.enumerate() {
            let name = app
                .file_stem()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let id = if n == 0 {
                format!("{}-app", p.id)
            } else {
                format!("{}-app-{}", p.id, n + 1)
            };
            add(id, name, "app", app);
        }
    }
    fold_bundled(&mut list);
    list
}

pub fn fold_bundled(list: &mut Vec<Item>) {
    let inside = |cli: &Item, app: &Item| cli.kind != "app" && cli.path.starts_with(&app.path);
    let folded: Vec<PathBuf> = list
        .iter()
        .filter(|app| app.kind == "app" && list.iter().any(|cli| inside(cli, app)))
        .map(|app| app.path.clone())
        .collect();
    list.retain(|i| i.kind == "app" || !folded.iter().any(|app| i.path.starts_with(app)));
    for app in list.iter_mut().filter(|i| folded.contains(&i.path)) {
        app.with_cli = true;
    }
}

pub fn brew_info(home: &Path) -> Option<Value> {
    let brew = find_bin("brew")?;
    let caskroom = brew.parent()?.parent()?.join("Caskroom");
    refresh_brew_index(&brew, home);
    let known = fs::read_to_string(brew_api(home).join("cask_names.txt")).unwrap_or_default();
    let known: Vec<&str> = known.lines().collect();
    let mut names: Vec<String> = Vec::new();
    for item in items(home, &HashMap::new()) {
        let name = match &item.source {
            Source::Formula(n) | Source::Cask(n) => n.clone(),
            _ if cli_cask(&item).is_some_and(|c| known.contains(&c)) => {
                cli_cask(&item).unwrap_or_default().to_string()
            }
            _ if item.kind == "app" => {
                let token = item
                    .path
                    .file_stem()
                    .map(|n| n.to_string_lossy().to_lowercase().replace(' ', "-"))
                    .unwrap_or_default();
                if token.is_empty()
                    || !(caskroom.join(&token).is_dir() || known.contains(&token.as_str()))
                {
                    continue;
                }
                token
            }
            _ => continue,
        };
        if !name.is_empty() && !names.contains(&name) {
            names.push(name);
        }
    }
    if names.is_empty() {
        return None;
    }
    let mut command = Spec::new(brew);
    command
        .args(["info", "--json=v2"])
        .args(&names)
        .env("HOMEBREW_NO_AUTO_UPDATE", "1");
    let (ok, text) = run_capped(&mut command, QUERY_LIMIT).ok()?;
    ok.then(|| serde_json::from_str(&text).ok()).flatten()
}

pub fn brew_api(home: &Path) -> PathBuf {
    home.join("Library/Caches/Homebrew/api")
}

pub const INDEX_AGE: Duration = Duration::from_secs(6 * 60 * 60);
pub static INDEX_TRIED: Mutex<Option<Instant>> = Mutex::new(None);
