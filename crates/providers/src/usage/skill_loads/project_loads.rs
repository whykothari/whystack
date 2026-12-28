use super::*;

const WORKTREES: &str = ".claude/worktrees";

pub(super) fn claude_folder(dir: &Path) -> String {
    dir.to_string_lossy().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect()
}

fn first_line_cwd(log: &Path) -> Option<PathBuf> {
    let file = BufReader::new(File::open(log).ok()?);
    let mut line = String::new();
    if is_zst(log) {
        let frame = ruzstd::decoding::StreamingDecoder::new(file).ok()?;
        BufReader::new(frame).read_line(&mut line).ok()?;
    } else {
        file.take(MAX_DECODED).read_line(&mut line).ok()?;
    }
    let value: Value = serde_json::from_str(&line).ok()?;
    value["payload"]["cwd"].as_str().or(value["cwd"].as_str()).map(PathBuf::from)
}

pub(super) fn log_cwd(kind: Kind, log: &Path) -> Option<PathBuf> {
    match kind {
        Kind::Codex | Kind::Pi => first_line_cwd(log),
        Kind::Copilot => copilot_cwd(log),
        Kind::Grok => {
            let summary = load(&log.with_file_name("summary.json"))?;
            summary["info"]["cwd"].as_str().map(PathBuf::from)
        }
        Kind::Claude | Kind::Antigravity => None,
    }
}

pub(super) fn is_of(dir: &Path, log: &Path, kind: Kind, claude_logs: &Path) -> bool {
    if kind != Kind::Claude {
        return log_cwd(kind, log).is_some_and(|cwd| works_in(dir, &cwd));
    }
    let folder = log.strip_prefix(claude_logs).ok().and_then(|p| p.iter().next()).unwrap_or_default();
    let folder = folder.to_string_lossy();
    folder == claude_folder(dir) || folder.starts_with(&format!("{}-", claude_folder(&dir.join(WORKTREES))))
}

fn works_in(dir: &Path, cwd: &Path) -> bool {
    cwd == dir || cwd.starts_with(dir.join(WORKTREES))
}

pub fn project_usage_json(dir: &str) -> Result<String, String> {
    let dir = whystack_projects::workspace::allowed(dir)?;
    let home = home().ok_or("cannot find your home folder")?;
    let (files, first_day) = log_files(&home);
    let claude_logs = home.join(SOURCES[0].dir);
    let mut loads: BTreeMap<String, ByProvider> = BTreeMap::new();
    for (counts, (path, source, _, _)) in count_all(&files, first_day).iter().zip(&files) {
        let source = &SOURCES[*source];
        let counts = counts.since(first_day);
        if counts.skills.is_empty() || !is_of(&dir, path, source.kind, &claude_logs) {
            continue;
        }
        for (name, n) in &counts.skills {
            *loads.entry(name.clone()).or_default().entry(source.id).or_default() += n;
        }
    }
    for session in opencode_sessions(&home, first_day).iter().filter(|s| works_in(&dir, &s.dir)) {
        for (name, n) in &session.counts.since(first_day).skills {
            *loads.entry(name.clone()).or_default().entry("opencode").or_default() += n;
        }
    }
    Ok(json!({ "days": DAYS, "loads": loads }).to_string())
}
