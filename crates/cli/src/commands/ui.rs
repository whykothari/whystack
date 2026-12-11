use crate::terminal::{fail, say};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use whystack_base::run_program::{self, Spec};
use whystack_stack::find_stack;

fn clone_top() -> Option<PathBuf> {
    let above = |path: PathBuf, levels: usize| path.ancestors().nth(levels).map(Path::to_path_buf);
    let from_starter = std::env::var_os("WHYSTACK_BIN").map(PathBuf::from).and_then(|path| above(path, 2));
    let from_program = std::env::current_exe().ok().and_then(|path| above(path, 3));
    [from_starter, from_program]
        .into_iter()
        .flatten()
        .find(|top| top.join("crates/ui/Cargo.toml").is_file() && top.join("Cargo.toml").is_file())
}

pub fn run(args: &[String]) -> ExitCode {
    let beside =
        std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("whystack-ui"))).filter(|p| p.is_file());
    let mut broken = None;
    let mut from_clone = || {
        let top = clone_top()?;
        run_program::find("cargo")?;
        let built = top.join("target/release/whystack-ui");
        if !built.is_file() {
            say("building whystack-ui once, which can take a minute");
            let built = run_program::run(
                Spec::new("cargo")
                    .args(["build", "--release", "--quiet", "-p", "whystack-ui"])
                    .current_dir(&top)
                    .with_stderr()
                    .limit(find_stack::CLI_LIMIT),
            );
            match built {
                Ok(out) if out.ok => {}
                Ok(out) => {
                    eprint!("{}", out.stderr);
                    broken =
                        Some("cannot build whystack-ui. Fix the error above, then run whystack ui again".to_string());
                    return None;
                }
                Err(e) => {
                    broken = Some(format!("cannot build whystack-ui: {e}"));
                    return None;
                }
            }
        }
        Some(built)
    };
    let found = from_clone().or_else(|| run_program::find("whystack-ui")).or(beside);
    if let Some(e) = broken {
        return fail(&e, 1);
    }
    let Some(program) = found else {
        return fail(
            "no whystack-ui on PATH. Install it: curl -fsSL https://tools.whykothari.com/whystack/install.sh | bash",
            1,
        );
    };
    let error = run_program::exec(Spec::new(program).args(args));
    fail(&error.to_string(), 1)
}
