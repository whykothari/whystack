use crate::run_program::{Spec, run_ok};
use crate::whystack_folders::state_dir;
use serde_json::Value;
use std::fs;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn handler(xml: String) -> Option<String> {
    let json =
        run_ok(Spec::new("/usr/bin/plutil").args(["-extract", "LSHandlers", "json", "-o", "-", "-"]).input(xml))?;
    let rows: Vec<Value> = serde_json::from_str(&json).ok()?;
    rows.iter()
        .filter(|row| row["LSHandlerContentType"] == "public.unix-executable")
        .flat_map(|row| [&row["LSHandlerRoleShell"], &row["LSHandlerRoleAll"]])
        .filter_map(Value::as_str)
        .find(|id| !id.is_empty() && *id != "-")
        .map(str::to_owned)
}

fn default_terminal() -> String {
    run_ok(Spec::new("/usr/bin/defaults").args([
        "export",
        "com.apple.LaunchServices/com.apple.launchservices.secure",
        "-",
    ]))
    .and_then(handler)
    .unwrap_or_else(|| "com.apple.Terminal".into())
}

fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn script(dir: &str, bin: &str, args: &[&str]) -> String {
    let command = std::iter::once(bin).chain(args.iter().copied()).map(quote).collect::<Vec<_>>().join(" ");
    format!("#!/bin/sh\ncd {} && exec {command}\n", quote(dir))
}

fn command_file(folder: PathBuf, contents: &str) -> std::io::Result<PathBuf> {
    fs::create_dir_all(&folder)?;
    for entry in fs::read_dir(&folder)?.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|ext| ext == "command")
            && let Ok(modified) = entry.metadata().and_then(|m| m.modified())
            && modified.elapsed().is_ok_and(|age| age > Duration::from_secs(86400))
        {
            let _ = fs::remove_file(path);
        }
    }
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let file = folder.join(format!("{stamp}.command"));
    fs::OpenOptions::new().write(true).create_new(true).mode(0o700).open(&file)?.write_all(contents.as_bytes())?;
    Ok(file)
}

pub fn launch(dir: &str, bin: &str, args: &[&str]) -> Result<Spec, String> {
    let id = default_terminal();
    let mut open = Spec::new("/usr/bin/open");
    if id.eq_ignore_ascii_case("com.mitchellh.ghostty") {
        open.args(["-na", "Ghostty.app", "--args"])
            .arg(format!("--working-directory={dir}"))
            .args(["-e", bin])
            .args(args);
    } else {
        let file = command_file(state_dir()?.join("open-in"), &script(dir, bin, args))
            .map_err(|e| format!("Cannot write the terminal command: {e}"))?;
        open.args(["-b", &id]).arg(file);
    }
    Ok(open)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "macos")]
    #[test]
    fn launch_services() {
        let sample = |shell: &str, all: &str, kind: &str| {
            format!(
                r#"<plist version="1.0"><dict><key>LSHandlers</key><array>
            <dict><key>LSHandlerRoleShell</key><string>unrelated</string></dict>
            <dict><key>LSHandlerRoleAll</key><string>{all}</string>
            <key>LSHandlerContentType</key><string>{kind}</string>
            <key>LSHandlerRoleShell</key><string>{shell}</string></dict></array></dict></plist>"#
            )
        };
        let kind = "public.unix-executable";
        let ghostty = "com.mitchellh.ghostty";
        assert_eq!(handler(sample(ghostty, "other", kind)).as_deref(), Some(ghostty));
        assert_eq!(handler(sample("-", ghostty, kind)).as_deref(), Some(ghostty));
        assert_eq!(handler(sample("-", "-", kind)), None);
        assert_eq!(handler(sample(ghostty, ghostty, "public.text")), None);
    }

    #[test]
    fn quotes_each_word() {
        let dir = "/a b/it's";
        assert_eq!(
            script(dir, "/bin/a b", &["--cd", dir]),
            r"#!/bin/sh
cd '/a b/it'\''s' && exec '/bin/a b' '--cd' '/a b/it'\''s'
"
        );
    }
}
