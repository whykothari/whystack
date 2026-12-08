use super::*;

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

pub fn run_act(act: &Act, state: &Path, out: &mut Vec<Line>) -> Result<(), String> {
    match act {
        Act::Run { program, args, dir, stdin } => {
            let mut spec = Spec::new(program);
            spec.args(args).limit(whystack_stack::find_stack::CLI_LIMIT);
            if let Some(d) = dir {
                spec.current_dir(d);
            }
            if let Some(s) = stdin {
                spec.input(s.clone());
            }
            match run_program::run(&spec) {
                Ok(o) if o.ok => Ok(()),
                _ => Err(format!("{program} {} failed", args.first().map(String::as_str).unwrap_or(""))),
            }
        }
        Act::Link { src, dst } => place_now(src, dst, state, out),
        Act::Unlink { path } => fs::remove_file(path).map_err(|e| format!("cannot remove {}: {e}", short(path))),
        Act::Try { program, args } => {
            let mut spec = Spec::new(program);
            spec.args(args).limit(whystack_stack::find_stack::CLI_LIMIT);
            if !run_program::run(&spec).is_ok_and(|o| o.ok) {
                out.push(Line::Say(format!(
                    "{program} {} failed, so the whystack plugin is not installed there. Run whystack link again later",
                    args.join(" ")
                )));
            }
            Ok(())
        }
    }
}

pub fn place_now(src: &Path, dst: &Path, state: &Path, say: &mut Vec<Line>) -> Result<(), String> {
    if fs::read_link(dst).is_ok_and(|t| t == src) {
        return Ok(());
    }
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let meta = fs::symlink_metadata(dst);
    if meta.as_ref().is_ok_and(|m| m.file_type().is_symlink()) {
        fs::remove_file(dst).map_err(|e| e.to_string())?;
    } else if meta.is_ok() {
        let home = whystack_stack::find_stack::home().unwrap_or_default();
        let rel = dst.strip_prefix(&home).unwrap_or(dst);
        let stamp = run_program::run_ok(Spec::new("date").arg("+%Y%m%d-%H%M%S")).unwrap_or_default();
        let backup = state.join("backup").join(stamp.trim()).join(rel);
        if let Some(parent) = backup.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::rename(dst, &backup).map_err(|e| e.to_string())?;
        say.push(Line::Say(format!("moved {} to {}", dst.display(), backup.display())));
    }
    std::os::unix::fs::symlink(src, dst).map_err(|e| format!("cannot link {}: {e}", dst.display()))
}

pub fn run_text(program: &str, args: &[&str]) -> String {
    run_program::run(Spec::new(program).args(args))
        .ok()
        .filter(|o| o.ok)
        .map(|o| o.stdout)
        .unwrap_or_default()
}
