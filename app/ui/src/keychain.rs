//! Secrets in the macOS Keychain, through the `security` command. Each item is a generic password whose service
//! name starts with whystack-ui. A secret goes to `security` on its stdin as hex, never in the arguments of a
//! process, which other accounts can see. Where there is no Keychain, each call fails, and the caller keeps no secret.

// In tests the real Keychain code stays unused, so tests never reach it.
#![cfg_attr(test, allow(dead_code))]

use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const SECURITY: &str = "/usr/bin/security";

/// A locked Keychain can ask for a password in a window. The page does not wait for it.
const LIMIT: Duration = Duration::from_secs(10);

/// True when this computer has the security command, so a Keychain can hold secrets.
pub fn available() -> bool {
    cfg!(target_os = "macos") && std::path::Path::new(SECURITY).is_file()
}

/// An account name that `security -i` reads as one word: safe characters stay, and any other name is hex.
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

/// Runs security with these arguments and this stdin, for at most LIMIT. Gives success and stdout.
fn run(args: &[&str], input: &str) -> Option<(bool, String)> {
    if !available() {
        return None;
    }
    let mut command = Command::new(SECURITY);
    // security runs in a process group of its own, and the whole group goes when it ends or takes too long.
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
    // The input goes in from its own thread, so the time limit also covers a security that stops reading.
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

/// Kills each process left in the process group of a child that ran with process_group(0), so none of them
/// keeps a pipe open. A group with no process left gives an error, which does not matter.
pub fn kill_group(group: u32) {
    let _ = Command::new("/bin/kill")
        .args(["-KILL", "--", &format!("-{group}")])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Tests never reach the real Keychain: each item lives in this map for the run of the tests.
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

/// Why a secret did not go in the Keychain.
#[derive(Debug, PartialEq)]
pub enum SetError {
    /// The secret is too long for one line of `security -i`. The Keychain itself works.
    TooLong,
    /// No Keychain took it: there is none, it is locked, or security failed.
    Failed,
}

/// The size of the line buffer of `security -i`. A line must be shorter, with its newline.
const MAX_LINE: usize = 4096;

/// The `security -i` line that saves a secret. The item holds the secret as hex text, given with -w as one word
/// of hex digits, so each byte of the secret takes two bytes of the line, and `find-generic-password -w` gives
/// the hex text back as it was.
fn set_line(service: &str, account: &str, secret: &str) -> Result<String, SetError> {
    let line = format!(
        "add-generic-password -U -s {} -a {} -w {}\n",
        word(service),
        word(account),
        hex(secret.as_bytes())
    );
    // security -i reads at most MAX_LINE - 1 bytes of a line, the newline included.
    if line.len() >= MAX_LINE {
        return Err(SetError::TooLong);
    }
    Ok(line)
}

/// Saves a secret, or replaces the one there.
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

/// The secret, if the Keychain has it.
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
        // A secret of 1,100 bytes fits on one line, and one that does not gets a clear error.
        let line = set_line("whystack-ui-mcp-secrets", "claude/a", &"k".repeat(1100)).unwrap();
        assert!(line.len() <= MAX_LINE && line.contains(&"6b".repeat(1100)));
        assert_eq!(
            set_line("s", "a", &"k".repeat(2100)),
            Err(SetError::TooLong)
        );
    }
}
