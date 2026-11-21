//! Secrets in the macOS Keychain, through the `security` command. Each item is a generic password whose service
//! name starts with whystack-ui. A secret goes to `security` on its stdin as hex, never in the arguments of a
//! process, which other accounts can see. Where there is no Keychain, each call fails, and the caller keeps no secret.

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
    let mut child = Command::new(SECURITY)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(input.as_bytes());
    }
    let mut stdout = child.stdout.take()?;
    let reader = thread::spawn(move || {
        let mut text = String::new();
        let _ = stdout.read_to_string(&mut text);
        text
    });
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if start.elapsed() < LIMIT => thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    Some((status.success(), reader.join().unwrap_or_default()))
}

/// Saves a secret, or replaces the one there. False when no Keychain took it.
/// The item holds the secret as hex text, so `find-generic-password -w` gives it back as it was.
pub fn set(service: &str, account: &str, secret: &str) -> bool {
    let line = format!(
        "add-generic-password -U -s {} -a {} -X {}\n",
        word(service),
        word(account),
        hex(hex(secret.as_bytes()).as_bytes())
    );
    run(&["-i"], &line).is_some_and(|(ok, _)| ok)
}

/// The secret, if the Keychain has it.
pub fn get(service: &str, account: &str) -> Option<String> {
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
    if !ok {
        return None;
    }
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
    }
}
