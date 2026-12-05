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

static OFF: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn turn_off() {
    OFF.store(true, std::sync::atomic::Ordering::Relaxed);
}

pub fn is_off() -> bool {
    OFF.load(std::sync::atomic::Ordering::Relaxed)
}

#[cfg(not(any(test, feature = "testing")))]
fn run(args: &[&str], input: &str) -> Option<(bool, Option<i32>, String)> {
    use crate::run_program::{self, Spec};
    const SECURITY: &str = "/usr/bin/security";
    if is_off() || !(cfg!(target_os = "macos") && std::path::Path::new(SECURITY).is_file()) {
        return None;
    }
    let out = run_program::run(
        Spec::new(SECURITY)
            .args(args)
            .input(input)
            .limit(std::time::Duration::from_secs(10)),
    )
    .ok()?;
    Some((out.ok, out.code, out.stdout))
}

pub fn kill_group(group: u32) {
    crate::run_program::kill_group(group);
}

#[cfg(any(test, feature = "testing"))]
static TEST_STORE: std::sync::Mutex<Option<std::collections::HashMap<(String, String), String>>> =
    std::sync::Mutex::new(None);

#[cfg(any(test, feature = "testing"))]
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

pub fn check_size(service: &str, account: &str, secret: &str) -> Result<(), SetError> {
    set_line(service, account, secret).map(|_| ())
}

pub fn set(service: &str, account: &str, secret: &str) -> Result<(), SetError> {
    let line = set_line(service, account, secret)?;
    #[cfg(any(test, feature = "testing"))]
    {
        let _ = line;
        test_store(|s| {
            s.insert((service.into(), account.into()), secret.into());
        });
        Ok(())
    }

    #[cfg(not(any(test, feature = "testing")))]
    if run(&["-i"], &line).is_some_and(|(ok, _, _)| ok) {
        Ok(())
    } else {
        Err(SetError::Failed)
    }
}

pub fn get(service: &str, account: &str) -> Option<String> {
    lookup(service, account).ok().flatten()
}

#[cfg(not(any(test, feature = "testing")))]
const NOT_FOUND: i32 = 44;

pub fn lookup(service: &str, account: &str) -> Result<Option<String>, String> {
    #[cfg(any(test, feature = "testing"))]
    return Ok(test_store(|s| s.get(&(service.into(), account.into())).cloned()));
    #[cfg(not(any(test, feature = "testing")))]
    {
        let (ok, code, out) = run(
            &[
                "find-generic-password",
                "-s",
                &word(service),
                "-a",
                &word(account),
                "-w",
            ],
            "",
        )
        .ok_or("the Keychain did not answer")?;
        match (ok, code) {
            (true, _) => unhex(out.trim())
                .map(Some)
                .ok_or_else(|| "the Keychain item is not readable".to_string()),
            (false, Some(NOT_FOUND)) => Ok(None),
            _ => Err("the Keychain did not answer".to_string()),
        }
    }
}

#[cfg(any(test, not(feature = "testing")))]
fn unhex(text: &str) -> Option<String> {
    let bytes = (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect::<Option<Vec<u8>>>()?;
    String::from_utf8(bytes).ok()
}

pub fn delete(service: &str, account: &str) {
    #[cfg(any(test, feature = "testing"))]
    return test_store(|s| {
        s.remove(&(service.into(), account.into()));
    });
    #[cfg(not(any(test, feature = "testing")))]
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
        assert_eq!(word("agent/my-server"), "agent/my-server");
        assert_eq!(word("other/a b"), "x-6f746865722f612062");
        assert_eq!(word("a\"b"), "x-612262");
        assert_eq!(unhex(&hex("é {}".as_bytes())).as_deref(), Some("é {}"));
        let line = set_line("whystack-ui-mcp-secrets", "agent/a", &"k".repeat(1100)).unwrap();
        assert!(line.len() <= MAX_LINE && line.contains(&"6b".repeat(1100)));
        assert_eq!(
            set_line("s", "a", &"k".repeat(2100)),
            Err(SetError::TooLong)
        );
    }
}
