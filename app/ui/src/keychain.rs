#![cfg_attr(test, allow(dead_code))]

use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const SECURITY: &str = "/usr/bin/security";

const LIMIT: Duration = Duration::from_secs(10);

pub fn available() -> bool {
    cfg!(target_os = "macos") && std::path::Path::new(SECURITY).is_file()
}

fn word(text: &str) -> String {
    let safe = !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._:@+/-".contains(c));
    if safe {
        text.to_string()
    } else {
        format!("x-{}", hex(text.as_bytes()))
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn run(args: &[&str], input: &str) -> Option<(bool, String)> {
    if !available() {
        return None;
    }
    let mut command = Command::new(SECURITY);
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = command
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    if let Some(mut stdin) = child.stdin.take() {
        let input = input.to_string();
        thread::spawn(move || {
            let _ = stdin.write_all(input.as_bytes());
        });
    }
    let mut stdout = child.stdout.take()?;
    let reader = thread::spawn(move || {
        let mut text = String::new();
        let _ = stdout.read_to_string(&mut text);
        text
    });
    let start = Instant::now();
    let group = child.id();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if start.elapsed() < LIMIT => thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                kill_group(group);
                return None;
            }
        }
    };
    kill_group(group);
    Some((status.success(), reader.join().unwrap_or_default()))
}

pub fn kill_group(group: u32) {
    let _ = Command::new("/bin/kill")
        .args(["-KILL", "--", &format!("-{group}")])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[cfg(test)]
static TEST_STORE: std::sync::Mutex<Option<std::collections::HashMap<(String, String), String>>> =
    std::sync::Mutex::new(None);

#[cfg(test)]
fn test_store<T>(
    f: impl FnOnce(&mut std::collections::HashMap<(String, String), String>) -> T,
) -> T {
    let mut store = TEST_STORE.lock().unwrap_or_else(|p| p.into_inner());
    f(store.get_or_insert_with(Default::default))
}

#[derive(Debug, PartialEq)]
pub enum SetError {
    TooLong,
    Failed,
}

const MAX_LINE: usize = 4096;

fn set_line(service: &str, account: &str, secret: &str) -> Result<String, SetError> {
    let line = format!(
        "add-generic-password -U -s {} -a {} -w {}\n",
        word(service),
        word(account),
        hex(secret.as_bytes())
    );
    if line.len() >= MAX_LINE {
        return Err(SetError::TooLong);
    }
    Ok(line)
}

pub fn set(service: &str, account: &str, secret: &str) -> Result<(), SetError> {
    let line = set_line(service, account, secret)?;
    #[cfg(test)]
    {
        let _ = line;
        test_store(|s| {
            s.insert((service.into(), account.into()), secret.into());
        });
        Ok(())
    }

    #[cfg(not(test))]
    if run(&["-i"], &line).is_some_and(|(ok, _)| ok) {
        Ok(())
    } else {
        Err(SetError::Failed)
    }
}

pub fn get(service: &str, account: &str) -> Option<String> {
    #[cfg(test)]
    return test_store(|s| s.get(&(service.into(), account.into())).cloned());
    #[cfg(not(test))]
    let (ok, out) = run(
        &[
            "find-generic-password",
            "-s",
            &word(service),
            "-a",
            &word(account),
            "-w",
        ],
        "",
    )?;
    #[cfg(not(test))]
    if !ok {
        return None;
    }

    #[cfg(not(test))]
    unhex(out.trim())
}

fn unhex(text: &str) -> Option<String> {
    let bytes = (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect::<Option<Vec<u8>>>()?;
    String::from_utf8(bytes).ok()
}

pub fn delete(service: &str, account: &str) {
    #[cfg(test)]
    return test_store(|s| {
        s.remove(&(service.into(), account.into()));
    });
    #[cfg(not(test))]
    let _ = run(
        &[
            "delete-generic-password",
            "-s",
            &word(service),
            "-a",
            &word(account),
        ],
        "",
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_one_word() {
        assert_eq!(word("claude/my-server"), "claude/my-server");
        assert_eq!(word("cursor/a b"), "x-637572736f722f612062");
        assert_eq!(word("a\"b"), "x-612262");
        assert_eq!(unhex(&hex("é {}".as_bytes())).as_deref(), Some("é {}"));
        let line = set_line("whystack-ui-mcp-secrets", "claude/a", &"k".repeat(1100)).unwrap();
        assert!(line.len() <= MAX_LINE && line.contains(&"6b".repeat(1100)));
        assert_eq!(
            set_line("s", "a", &"k".repeat(2100)),
            Err(SetError::TooLong)
        );
    }
}
