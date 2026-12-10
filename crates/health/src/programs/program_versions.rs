use std::path::{Path, PathBuf};
use std::time::Duration;
use whystack_base::run_program::{self, Spec};

pub const CLI: &str = "whystack-cli";
pub const UI: &str = "whystack-ui";
pub const MCP: &str = "whystack-mcp";
pub const STAMP: Option<&str> = option_env!("WHYSTACK_VERSION");
pub const VERSION: &str = match STAMP {
    Some(version) => version,
    None => concat!(env!("CARGO_PKG_VERSION"), "-dev"),
};
const LIMIT: Duration = Duration::from_secs(3);

pub fn line(program: &str, version: &str) -> String {
    format!("{program} {version}")
}

pub fn parse(text: &str) -> Option<String> {
    let word = text.lines().next()?.split_whitespace().last()?;
    word.starts_with(|c: char| c.is_ascii_digit()).then(|| word.to_string())
}

pub fn sibling(name: &str) -> Option<PathBuf> {
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join(name)))
        .filter(|path| path.is_file());
    beside.or_else(|| run_program::find(name))
}

pub fn version_of(program: &Path) -> Option<String> {
    let out = run_program::run(Spec::new(program).arg("--version").limit(LIMIT)).ok()?;
    out.ok.then(|| parse(&out.stdout)).flatten()
}

pub fn from_clone(version: &str) -> bool {
    version.ends_with("-dev")
}

pub fn mismatch(own: (&str, &str), other: (&str, &str)) -> Option<String> {
    (own.1 != other.1 && !from_clone(own.1) && !from_clone(other.1)).then(|| {
        format!(
            "{} is {} and {} is {}. One release ships both programs, so an update stopped halfway. Run whystack self-update",
            own.0, own.1, other.0, other.1
        )
    })
}

pub fn check(own: (&str, &str), other: &str) -> Option<String> {
    if from_clone(own.1) {
        return None;
    }
    let version = version_of(&sibling(other)?)?;
    mismatch(own, (other, &version))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_version_line() {
        assert_eq!(parse(&line(CLI, "1.2.3")), Some("1.2.3".to_string()));
        assert_eq!(parse("whystack-ui: unknown option --version"), None);
        assert_eq!(parse(""), None);
    }

    #[test]
    fn names_both_programs_on_a_mismatch() {
        let said = mismatch((CLI, "1.2.0"), (UI, "1.1.0")).unwrap();
        assert!(said.contains("whystack-cli is 1.2.0 and whystack-ui is 1.1.0"));
        assert_eq!(mismatch((CLI, "1.2.0"), (UI, "1.2.0")), None);
        assert_eq!(mismatch((CLI, "0.1.0-dev"), (UI, "1.2.0")), None);
        assert_eq!(mismatch((CLI, "1.2.0"), (UI, "0.1.0-dev")), None);
        assert_eq!(check((CLI, "0.1.0-dev"), "no-such-program"), None);
    }

    #[test]
    fn asks_a_program_for_its_version() {
        let dir = std::env::temp_dir().join(format!("whystack-version-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let program = dir.join("whystack-ui");
        std::fs::write(&program, "#!/bin/sh\necho whystack-ui 9.9.9\n").unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(version_of(&program), Some("9.9.9".to_string()));
        std::fs::write(&program, "#!/bin/sh\necho unknown option >&2\nexit 2\n").unwrap();
        assert_eq!(version_of(&program), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
