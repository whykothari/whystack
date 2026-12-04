use super::*;

pub const WORKTREE: &str = "worktree";
pub const MAX_TEXT: usize = 256 * 1024;
pub const MAX_COMMITS: &str = "60";

pub static RUN: Mutex<()> = Mutex::new(());

pub const LOCK_FILE: &str = ".whystack.lock";
pub const LOCK_WAIT: std::time::Duration = std::time::Duration::from_secs(30);

pub const WRITERS: [&str; 5] = ["link", "deps", "mode", "init", "allow"];

pub struct RunLock {
    pub _run: MutexGuard<'static, ()>,
    pub file: Option<fs::File>,
}

impl RunLock {
    pub fn holds_file(&self) -> bool {
        self.file.is_some()
    }
}

pub fn one_at_a_time() -> RunLock {
    RunLock {
        _run: RUN.lock().unwrap_or_else(|poisoned| poisoned.into_inner()),
        file: None,
    }
}

pub fn stack_writer() -> Result<RunLock, String> {
    let mut lock = one_at_a_time();
    if std::env::var_os("WHYSTACK_LOCKED").is_some_and(|v| v == "1") {
        return Ok(lock);
    }
    let path = root()?.join(LOCK_FILE);
    if fs::symlink_metadata(&path).is_ok_and(|m| !m.is_file()) {
        return Err(format!(
            "{LOCK_FILE} in the stack is not a plain file, so the page does not use it; remove it"
        ));
    }
    let file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| format!("cannot open the lock {LOCK_FILE}: {e}"))?;
    let start = std::time::Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => break,
            Err(fs::TryLockError::WouldBlock) if start.elapsed() < LOCK_WAIT => {
                thread::sleep(std::time::Duration::from_millis(100))
            }
            Err(fs::TryLockError::WouldBlock) => {
                return Err(format!(
                    "another whystack holds {LOCK_FILE} in the stack. Wait for it to finish, then try again"
                ));
            }
            Err(fs::TryLockError::Error(e)) => {
                return Err(format!("cannot lock {LOCK_FILE}: {e}"));
            }
        }
    }
    lock.file = Some(file);
    Ok(lock)
}

pub fn git(args: &[&str]) -> Result<Vec<u8>, String> {
    let out = runner::run(
        Spec::new("git")
            .arg("-C")
            .arg(root()?)
            .args(args)
            .limit(crate::setup::CLI_LIMIT)
            .with_stderr(),
    )
    .map_err(|e| format!("cannot run git: {e}"))?;
    if !out.ok {
        return Err(format!(
            "git {} failed: {}",
            args.join(" "),
            out.stderr.trim()
        ));
    }
    Ok(out.stdout.into_bytes())
}

pub fn lines(bytes: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(bytes)
        .lines()
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

pub fn split_z(bytes: &[u8]) -> Vec<String> {
    bytes
        .split(|b| *b == 0)
        .filter(|part| !part.is_empty())
        .map(|part| String::from_utf8_lossy(part).into_owned())
        .collect()
}

pub fn is_git() -> bool {
    let top = git(&["rev-parse", "--show-toplevel"]).ok();
    let top = top
        .and_then(|out| lines(&out).pop())
        .and_then(|dir| fs::canonicalize(dir).ok());
    top.is_some() && top == root().ok()
}

pub fn current_branch() -> Result<String, String> {
    if !is_git() {
        return Ok(String::new());
    }
    Ok(lines(&git(&["branch", "--show-current"])?)
        .pop()
        .unwrap_or_default())
}

pub fn is_top(path: &str) -> bool {
    path.starts_with(".claude-plugin/") || path.starts_with(".agents/plugins/")
}

pub const STACK_FOLDERS: [&str; 4] = ["roles", "tools", "agents", "mods"];

pub fn to_page(path: &str) -> Option<String> {
    let first = path.split('/').next().unwrap_or("");
    (is_top(path) || STACK_FOLDERS.contains(&first)).then(|| path.to_string())
}

pub fn is_plain_file(root: &Path, path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_file()) && inside(root, path)
}

pub fn inside(root: &Path, path: &Path) -> bool {
    let (Ok(root), Some(Ok(parent))) =
        (fs::canonicalize(root), path.parent().map(fs::canonicalize))
    else {
        return false;
    };
    parent.starts_with(root)
}

pub fn paths(reference: &str, scope: &[&str]) -> Result<Vec<String>, String> {
    let list = if reference == WORKTREE && !is_git() {
        let root = root()?;
        let mut found = Vec::new();
        for path in scope {
            walk(&root, &root.join(path), &mut found);
        }
        found
    } else if reference == WORKTREE {
        let mut args = vec![
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
            "--",
        ];
        args.extend(scope);
        let root = root()?;
        split_z(&git(&args)?)
            .into_iter()
            .filter(|path| is_plain_file(&root, &root.join(path)))
            .collect()
    } else {
        let mut args = vec!["ls-tree", "-r", "-z", "--name-only", reference, "--"];
        args.extend(scope);
        split_z(&git(&args)?)
    };
    let mut list: Vec<String> = list.iter().filter_map(|p| to_page(p)).collect();
    list.sort();
    list.dedup();
    Ok(list)
}

pub fn walk(root: &Path, path: &Path, found: &mut Vec<String>) {
    if is_plain_file(root, path) {
        if let Some(rel) = path.strip_prefix(root).ok().and_then(Path::to_str) {
            found.push(rel.to_string());
        }
        return;
    }
    if !fs::symlink_metadata(path).is_ok_and(|m| m.is_dir()) {
        return;
    }
    let Ok(entries) = fs::read_dir(path) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let skip = entry.file_type().is_ok_and(|t| t.is_dir())
            && (name.starts_with('.') || name == "node_modules");
        if !skip {
            walk(root, &entry.path(), found);
        }
    }
}

pub fn to_text(bytes: Vec<u8>) -> Option<String> {
    if bytes.len() > MAX_TEXT {
        return None;
    }
    String::from_utf8(bytes).ok()
}

pub fn texts(reference: &str, paths: &[&String]) -> Result<Vec<Option<String>>, String> {
    if reference == WORKTREE {
        let root = root()?;
        return Ok(paths
            .iter()
            .map(|path| {
                let full = root.join(path);
                if !is_plain_file(&root, &full) {
                    return None;
                }
                fs::read(full).ok().and_then(to_text)
            })
            .collect());
    }
    cat_files(reference, paths)
}

pub fn wanted(path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    match parts.as_slice() {
        ["roles" | "tools", _, "plugin.json" | "mcp.json"] => true,
        ["roles", _, "config", name] => name.ends_with(".toml"),
        ["roles" | "tools", _, "skills", _, _, ..] => true,
        [".claude-plugin", "marketplace.json"] | [".agents", "plugins", "marketplace.json"] => true,
        ["mods", _, ".claude-plugin", "plugin.json"] | ["mods", _, "hooks", "hooks.json"] => true,
        ["agents", ..] => true,
        _ => false,
    }
}

pub fn files_json(reference: &str) -> Result<String, String> {
    let scope = [
        "roles",
        "tools",
        "agents",
        "mods",
        ".claude-plugin/marketplace.json",
        ".agents/plugins/marketplace.json",
    ];
    let all = paths(reference, &scope)?;
    let read: Vec<&String> = all
        .iter()
        .filter(|path| wanted(path) && !path.contains('\n'))
        .collect();
    let mut found = texts(reference, &read)?.into_iter();
    let files: Vec<Value> = all
        .iter()
        .map(|path| {
            let text = if read.contains(&path) {
                found.next().flatten()
            } else {
                None
            };
            json!({ "path": path, "text": text })
        })
        .collect();
    Ok(json!({ "ref": reference, "files": files, "times": file_times(reference) }).to_string())
}

fn file_times(reference: &str) -> serde_json::Map<String, Value> {
    if reference == WORKTREE && !is_git() {
        return serde_json::Map::new();
    }
    let rev = if reference == WORKTREE {
        "HEAD"
    } else {
        reference
    };
    let log = git(&[
        "log",
        "--format=@%ct",
        "--name-only",
        rev,
        "--",
        "roles",
        "tools",
    ]);
    parse_times(&String::from_utf8_lossy(&log.unwrap_or_default()))
}

pub fn parse_times(log: &str) -> serde_json::Map<String, Value> {
    let mut times = serde_json::Map::new();
    let mut at = 0_u64;
    for line in log.lines().filter(|line| !line.is_empty()) {
        if let Some(stamp) = line.strip_prefix('@') {
            at = stamp.parse().unwrap_or(0);
        } else if !times.contains_key(line) {
            times.insert(line.to_string(), json!(at));
        }
    }
    times
}

pub fn cat_files(reference: &str, paths: &[&String]) -> Result<Vec<Option<String>>, String> {
    let mut child = runner::spawn_with(
        Spec::new("git")
            .arg("-C")
            .arg(root()?)
            .args(["cat-file", "--batch"]),
        Stdio::piped(),
        Stdio::piped(),
        Stdio::inherit(),
    )
    .map_err(|e| format!("cannot run git: {e}"))?;
    let input: String = paths.iter().map(|p| format!("{reference}:{p}\n")).collect();
    let mut stdin = child.stdin.take().expect("stdin is piped");
    let writer = thread::spawn(move || stdin.write_all(input.as_bytes()));
    let mut out = Vec::new();
    child
        .stdout
        .take()
        .expect("stdout is piped")
        .read_to_end(&mut out)
        .map_err(|e| format!("cannot read git output: {e}"))?;
    let _ = writer.join();
    child
        .wait()
        .map_err(|e| format!("git cat-file failed: {e}"))?;

    let mut texts = Vec::with_capacity(paths.len());
    let mut rest = out.as_slice();
    for _ in paths {
        let end = rest
            .iter()
            .position(|b| *b == b'\n')
            .ok_or("git cat-file output ended early")?;
        let header = String::from_utf8_lossy(&rest[..end]).into_owned();
        rest = &rest[end + 1..];
        if header.ends_with(" missing") {
            texts.push(None);
            continue;
        }
        let size: usize = header
            .rsplit(' ')
            .next()
            .and_then(|s| s.parse().ok())
            .ok_or_else(|| format!("unexpected git cat-file header: {header}"))?;
        let blob = rest
            .get(..size)
            .ok_or("git cat-file output ended early")?
            .to_vec();
        rest = rest.get(size + 1..).unwrap_or_default();
        texts.push(to_text(blob));
    }
    Ok(texts)
}

pub fn changes_json(reference: &str) -> Result<String, String> {
    if !is_git() {
        return Ok(json!({ "ref": reference, "commits": [] }).to_string());
    }
    let out = git(&[
        "log",
        reference,
        "-n",
        MAX_COMMITS,
        "--no-merges",
        "--format=%x1e%h%x1f%as%x1f%s",
        "--name-only",
        "--",
        "roles",
        "agents",
    ])?;
    let text = String::from_utf8_lossy(&out);
    let commits: Vec<Value> = text
        .split('\x1e')
        .filter(|chunk| !chunk.trim().is_empty())
        .filter_map(|chunk| {
            let mut rows = chunk.lines();
            let mut head = rows.next()?.split('\x1f');
            let (hash, date, subject) = (head.next()?, head.next()?, head.next()?);
            let mut parts: Vec<String> = rows
                .filter_map(to_page)
                .filter(|r| !r.is_empty())
                .map(|r| part_of(&r))
                .collect();
            parts.sort();
            parts.dedup();
            Some(json!({ "hash": hash, "date": date, "subject": subject, "parts": parts }))
        })
        .collect();
    Ok(json!({ "ref": reference, "commits": commits }).to_string())
}
