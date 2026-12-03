use crate::{fail, say};
use std::fs;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use whystack_core::runner::{self, Spec};
use whystack_core::setup;

const DEFAULT_STACK: &str = "https://github.com/whykothari/whystack-default.git";

enum Kind {
    Default,
    Empty,
    From(String),
}

pub fn share_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(bin) = std::env::var_os("WHYSTACK_BIN").map(PathBuf::from)
        && let Some(share) = bin.parent().and_then(Path::parent)
    {
        dirs.push(share.to_path_buf());
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(top) = exe.ancestors().nth(3)
    {
        dirs.push(top.join("app"));
    }
    if let Some(home) = setup::home() {
        dirs.push(home.join(".local/share/whystack"));
    }
    dirs
}

fn shown(dir: &Path) -> String {
    match setup::home().and_then(|h| dir.strip_prefix(h).ok().map(Path::to_path_buf)) {
        Some(rest) => format!("~/{}", rest.display()),
        None => dir.display().to_string(),
    }
}

fn parse(args: &[String]) -> Result<Option<Kind>, String> {
    let mut kind = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--default" => kind = Some(Kind::Default),
            "--empty" => kind = Some(Kind::Empty),
            "--from" => {
                i += 1;
                let from = args.get(i).filter(|f| !f.is_empty());
                kind = Some(Kind::From(from.ok_or("--from needs a git URL or a folder")?.clone()));
            }
            other => return Err(format!("unknown option {other}")),
        }
        i += 1;
    }
    Ok(kind)
}

fn clear(dir: &Path) {
    if fs::symlink_metadata(dir).is_ok_and(|m| m.file_type().is_symlink()) {
        let _ = fs::remove_file(dir);
    }
    if dir.is_dir() {
        let _ = fs::remove_dir(dir);
    }
}

fn clone(url: &str, home: &Path, dir: &Path) -> Result<(), String> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let new = home.join(format!(".stack-clone.{}{stamp}", std::process::id()));
    fs::create_dir(&new).map_err(|e| format!("cannot make {}: {e}", new.display()))?;
    let into = new.join("stack");
    let cloned = runner::run(
        Spec::new("git")
            .env("GIT_TERMINAL_PROMPT", "0")
            .args(["clone", "--quiet", "--", url])
            .arg(&into)
            .limit(setup::CLI_LIMIT),
    );
    let failed = match cloned {
        Ok(out) if out.ok => None,
        Ok(_) => Some(format!("cannot clone {url}. If the repo is private, sign git in to GitHub first, then try again. Nothing changed.")),
        Err(e) => Some(format!("cannot clone {url}: {e}. Nothing changed.")),
    };
    if let Some(e) = failed {
        let _ = fs::remove_dir_all(&new);
        return Err(e);
    }
    if !into.join("roles").is_dir() {
        let _ = fs::remove_dir_all(&new);
        return Err(format!("{url} has no roles/ folder at its top, so it is not a stack. Nothing changed."));
    }
    clear(dir);
    fs::rename(&into, dir).map_err(|e| format!("cannot move the clone to {}: {e}", dir.display()))?;
    let _ = fs::remove_dir(&new);
    Ok(())
}

fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

fn empty(dir: &Path) -> Result<(), String> {
    let skeleton = share_dirs()
        .into_iter()
        .map(|d| d.join("skeleton"))
        .find(|d| d.is_dir())
        .ok_or("no skeleton found; install whystack again")?;
    copy_tree(&skeleton, dir).map_err(|e| format!("cannot copy the skeleton: {e}"))?;
    for file in ["README.md", ".claude-plugin/marketplace.json", ".agents/plugins/marketplace.json"] {
        let path = dir.join(file);
        let text = fs::read_to_string(&path).map_err(|e| format!("cannot read {file}: {e}"))?;
        whystack_core::atomic::write(&path, text.replace("__NAME__", "whystack-home"), None)
            .map_err(|e| format!("cannot write {file}: {e}"))?;
    }
    Ok(())
}

fn link_to(from: &str, dir: &Path) -> Result<(), String> {
    let from = match (from.strip_prefix('~'), setup::home()) {
        (Some(rest), Some(home)) => format!("{}{rest}", home.display()),
        _ => from.to_string(),
    };
    if !Path::new(&from).join("roles").is_dir() {
        return Err(format!("{from} has no roles/ folder, so it is not a stack"));
    }
    let from = fs::canonicalize(&from).map_err(|e| e.to_string())?;
    clear(dir);
    std::os::unix::fs::symlink(&from, dir).map_err(|e| format!("cannot link {}: {e}", dir.display()))?;
    say(&format!("linked {} to {}", dir.display(), from.display()));
    Ok(())
}

pub fn init(args: &[String]) -> ExitCode {
    let kind = match parse(args) {
        Ok(Some(kind)) => kind,
        Ok(None) if std::io::stdin().is_terminal() => {
            print!("Use the default stack? It has roles such as engineering, design, and marketing. [Y/n] ");
            let _ = std::io::Write::flush(&mut std::io::stdout());
            let mut reply = String::new();
            let _ = std::io::stdin().read_line(&mut reply);
            if reply.trim_start().starts_with(['n', 'N']) { Kind::Empty } else { Kind::Default }
        }
        Ok(None) => return fail("pick a stack: --default, --empty, or --from <git URL or folder>", 2),
        Err(e) => return fail(&e, 2),
    };
    let Some(home) = setup::whystack_home() else {
        return fail("cannot find your home folder", 1);
    };
    let dir = home.join("stack");
    if home.join("roles").is_dir() {
        return fail(&format!("{} holds a stack in the old layout, at its top. Move that folder away, then run whystack init again", home.display()), 1);
    }
    if fs::read_dir(&dir).is_ok_and(|mut d| d.next().is_some()) {
        return fail(&format!("{} is not empty", dir.display()), 1);
    }
    if let Err(e) = fs::create_dir_all(&home) {
        return fail(&format!("cannot make {}: {e}", home.display()), 1);
    }
    let default = std::env::var("WHYSTACK_DEFAULT_STACK").unwrap_or_else(|_| DEFAULT_STACK.to_string());
    let done = match kind {
        Kind::Default => clone(&default, &home, &dir),
        Kind::Empty => empty(&dir),
        Kind::From(from) if ["https://", "ssh://", "git@"].iter().any(|p| from.starts_with(p)) => {
            clone(&from, &home, &dir)
        }
        Kind::From(from) => link_to(&from, &dir),
    };
    if let Err(e) = done {
        return fail(&e, 1);
    }
    say(&format!("put your stack in {}. Run whystack check", shown(&dir)));
    ExitCode::SUCCESS
}

pub fn ui(args: &[String]) -> ExitCode {
    let beside = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.join("whystack-ui")))
        .filter(|p| p.is_file());
    let mut broken = None;
    let found = runner::find("whystack-ui").or(beside).or_else(|| {
        let app = share_dirs().into_iter().find(|d| d.join("ui/Cargo.toml").is_file())?;
        let top = app.parent().filter(|t| t.join("Cargo.toml").is_file())?.to_path_buf();
        runner::find("cargo")?;
        let built = top.join("target/release/whystack-ui");
        if !built.is_file() {
            say("building whystack-ui once, which can take a minute");
            let built = runner::run(
                Spec::new("cargo")
                    .args(["build", "--release", "--quiet", "-p", "whystack-ui"])
                    .current_dir(&top)
                    .with_stderr()
                    .limit(setup::CLI_LIMIT),
            );
            match built {
                Ok(out) if out.ok => {}
                Ok(out) => {
                    eprint!("{}", out.stderr);
                    broken = Some("cannot build whystack-ui. Fix the error above, then run whystack ui again".to_string());
                    return None;
                }
                Err(e) => {
                    broken = Some(format!("cannot build whystack-ui: {e}"));
                    return None;
                }
            }
        }
        Some(built)
    });
    if let Some(e) = broken {
        return fail(&e, 1);
    }
    let Some(program) = found else {
        return fail("no whystack-ui on PATH. Install it: curl -fsSL https://tools.whykothari.com/whystack/install.sh | bash", 1);
    };
    let error = runner::exec(Spec::new(program).args(args));
    fail(&error.to_string(), 1)
}
