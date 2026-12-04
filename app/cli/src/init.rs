use crate::{fail, say};
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use whystack_core::runner::{self, Spec};
use whystack_core::health::init::Kind;
use whystack_core::setup;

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
    match whystack_core::health::init::init(kind) {
        Ok(said) => {
            said.iter().for_each(|line| say(line));
            ExitCode::SUCCESS
        }
        Err(e) => fail(&e, 1),
    }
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
