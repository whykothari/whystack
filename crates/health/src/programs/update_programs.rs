use std::fs;
use std::path::{Path, PathBuf};
use whystack_base::run_program;
use whystack_stack::find_stack::{self, short};

pub const INSTALLER: &str = "https://tools.whykothari.com/whystack/install.sh";

pub fn clone_of(exe: &Path) -> Option<PathBuf> {
    let top = exe.ancestors().nth(3)?;
    top.join("crates/cli/Cargo.toml").is_file().then(|| top.to_path_buf())
}

pub fn self_update(exe: &Path) -> Result<Vec<String>, String> {
    if let Some(top) = clone_of(exe) {
        return Ok(vec![format!(
            "this whystack runs from the clone {}. Update it there with git pull. The next run builds it again",
            short(&top)
        )]);
    }
    let (mut spec, script) =
        whystack_base::install_script::fetch(INSTALLER, &whystack_base::whystack_folders::state_dir()?)?;
    let ran = run_program::run(spec.with_stderr().limit(find_stack::CLI_LIMIT));
    let _ = fs::remove_file(&script);
    let out = ran.map_err(|e| format!("cannot run the installer: {e}"))?;
    let mut said: Vec<String> = out.all().lines().map(str::to_string).collect();
    if !out.ok {
        return Err(format!(
            "the installer failed, so the programs can be at 2 versions. Run whystack doctor\n{}",
            said.join("\n")
        ));
    }
    said.push("updated whystack-cli, whystack-ui, and whystack-mcp together. Run whystack doctor to check".to_string());
    Ok(said)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_a_clone_from_an_install() {
        let top = std::env::temp_dir().join(format!("whystack-selfupdate-{}", std::process::id()));
        let _ = fs::remove_dir_all(&top);
        fs::create_dir_all(top.join("target/release")).unwrap();
        let exe = top.join("target/release/whystack-cli");
        assert_eq!(clone_of(&exe), None);
        fs::create_dir_all(top.join("crates/cli")).unwrap();
        fs::write(top.join("crates/cli/Cargo.toml"), "").unwrap();
        assert_eq!(clone_of(&exe), Some(top.clone()));
        let _ = fs::remove_dir_all(&top);
    }
}
