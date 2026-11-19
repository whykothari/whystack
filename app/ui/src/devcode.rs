//! The dev code opens the dev view. The binary holds only a slow, salted hash of each code, so no code is in the repo.
//! The server checks the code, keeps it in ~/.config/whystack/dev-code, and refuses the dev routes without it.
//! This keeps the dev tools away from normal users. A person who patches their own binary can still skip it.

use crate::pbkdf2::{HASH_LENGTH, pbkdf2_sha256};
use crate::setup::home;
use serde_json::{Value, json};
use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::sync::Mutex;

pub const CODE_LENGTH: usize = 10;
const SALT_LENGTH: usize = 16;
// OWASP's 2023 count for PBKDF2-HMAC-SHA256. Each check, and so each guess, takes under 1 s in a release build.
const ROUNDS: u32 = 600_000;

/// Each dev: {"username": {"salt": hex, "hash": hex}}. `whystack-ui --new-dev <username>` makes an entry.
const DEVS: &str = include_str!("devs.json");

fn derive(code: &str, salt: &[u8]) -> [u8; HASH_LENGTH] {
    let mut out = [0; HASH_LENGTH];
    pbkdf2_sha256(code.as_bytes(), salt, ROUNDS, &mut out);
    out
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    text.len()
        .is_multiple_of(2)
        .then(|| {
            (0..text.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
                .collect()
        })
        .flatten()
}

fn random_bytes(n: usize) -> Vec<u8> {
    let mut bytes = vec![0; n];
    fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .expect("cannot read /dev/urandom");
    bytes
}

fn matches(devs: &str, username: &str, code: &str) -> bool {
    let Ok(devs) = serde_json::from_str::<Value>(devs) else {
        return false;
    };
    let entry = &devs[username];
    let (Some(salt), Some(hash)) = (
        entry["salt"].as_str().and_then(unhex),
        entry["hash"].as_str().and_then(unhex),
    ) else {
        return false;
    };
    let found = derive(code, &salt);
    // Compare every byte, so the time does not show how many bytes match.
    hash.len() == found.len() && hash.iter().zip(found).fold(0, |acc, (a, b)| acc | (a ^ b)) == 0
}

fn code_file() -> Option<PathBuf> {
    home().map(|h| h.join(".config/whystack/dev-code"))
}

/// The checked dev on this computer. A check takes under 1 s, so the server keeps the answer until it stops.
static DEV: Mutex<Option<Option<String>>> = Mutex::new(None);

fn set_dev(dev: Option<String>) {
    *DEV.lock().unwrap_or_else(|p| p.into_inner()) = Some(dev);
}

pub fn dev() -> Option<String> {
    if let Some(dev) = DEV.lock().unwrap_or_else(|p| p.into_inner()).clone() {
        return dev;
    }
    let saved: Value = code_file()
        .and_then(|f| fs::read_to_string(f).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    let dev = match (saved["username"].as_str(), saved["code"].as_str()) {
        (Some(username), Some(code)) if matches(DEVS, username, code) => Some(username.to_string()),
        _ => None,
    };
    set_dev(dev.clone());
    dev
}

pub fn get_json() -> Result<String, String> {
    Ok(json!({ "username": dev() }).to_string())
}

/// Saves the code only when it matches, so the file never holds other data.
pub fn set_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let (Some(username), Some(code)) = (value["username"].as_str(), value["code"].as_str()) else {
        return Err("send a username and a code".to_string());
    };
    if code.len() != CODE_LENGTH || !matches(DEVS, username, code) {
        return Ok(json!({ "username": null }).to_string());
    }
    let file = code_file().ok_or("cannot find your home folder")?;
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("cannot make {}: {e}", dir.display()))?;
    }
    fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&file)
        .and_then(|mut f| {
            f.write_all(
                json!({ "username": username, "code": code })
                    .to_string()
                    .as_bytes(),
            )
        })
        .map_err(|e| format!("cannot write {}: {e}", file.display()))?;
    set_dev(Some(username.to_string()));
    Ok(json!({ "username": username }).to_string())
}

pub fn forget_json() -> Result<String, String> {
    if let Some(file) = code_file() {
        match fs::remove_file(&file) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("cannot remove {}: {e}", file.display())),
        }
    }
    set_dev(None);
    Ok(json!({ "username": null }).to_string())
}

/// A new random code for a dev, and the entry to add to ui/src/devs.json.
pub fn new_dev(username: &str) -> (String, String) {
    let code: String = random_bytes(64)
        .into_iter()
        // 234 is 9 * 26. Bytes above it would make the first letters more likely.
        .filter(|b| *b < 234)
        .take(CODE_LENGTH)
        .map(|b| char::from(b'A' + b % 26))
        .collect();
    assert_eq!(code.len(), CODE_LENGTH, "not enough random bytes");
    let salt = random_bytes(SALT_LENGTH);
    let entry = json!({ username: { "salt": hex(&salt), "hash": hex(&derive(&code, &salt)) } });
    (code, entry.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_a_new_code() {
        let (code, entry) = new_dev("someone");
        assert_eq!(code.len(), CODE_LENGTH);
        assert!(code.bytes().all(|b| b.is_ascii_uppercase()));
        assert!(matches(&entry, "someone", &code));
        assert!(!matches(&entry, "someone", "AAAAAAAAAA"));
        assert!(!matches(&entry, "other", &code));
    }
}
