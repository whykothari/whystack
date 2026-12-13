use ring::aead::{AES_256_GCM, Aad, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
use ring::digest::{SHA256, digest};
use ring::rand::{SecureRandom, SystemRandom};
use std::path::Path;
use std::sync::Mutex;

pub const SERVICE: &str = "whystack-vault";
const KEY_LEN: usize = 32;

static KEY: Mutex<Option<(String, [u8; KEY_LEN])>> = Mutex::new(None);

pub fn account_for(state: &Path) -> String {
    let hash = digest(&SHA256, state.to_string_lossy().as_bytes());
    format!("state-{}", hex(&hash.as_ref()[..8]))
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    let text = text.trim();
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok()).collect()
}

pub fn random(len: usize) -> Result<Vec<u8>, String> {
    let mut bytes = vec![0u8; len];
    SystemRandom::new().fill(&mut bytes).map_err(|_| "the system gave no random bytes".to_string())?;
    Ok(bytes)
}

pub fn random_hex(len: usize) -> Result<String, String> {
    random(len).map(|bytes| hex(&bytes))
}

fn to_key(bytes: &[u8]) -> Option<[u8; KEY_LEN]> {
    bytes.try_into().ok()
}

#[cfg(any(test, feature = "testing"))]
fn os_store() -> bool {
    true
}

#[cfg(all(not(any(test, feature = "testing")), target_os = "macos"))]
fn os_store() -> bool {
    Path::new("/usr/bin/security").is_file()
}

#[cfg(all(not(any(test, feature = "testing")), not(target_os = "macos")))]
fn os_store() -> bool {
    crate::run_program::find("secret-tool").is_some()
}

#[cfg(any(test, feature = "testing"))]
fn os_get(account: &str) -> Result<Option<String>, String> {
    Ok(TEST_KEY.lock().unwrap().get(account).cloned())
}

#[cfg(any(test, feature = "testing"))]
fn os_set(account: &str, text: &str) -> Result<(), String> {
    TEST_KEY.lock().unwrap().insert(account.to_string(), text.to_string());
    Ok(())
}

#[cfg(any(test, feature = "testing"))]
fn os_forget(account: &str) {
    TEST_KEY.lock().unwrap().remove(account);
}

#[cfg(all(not(any(test, feature = "testing")), target_os = "macos"))]
fn os_forget(account: &str) {
    crate::macos_keychain::delete(SERVICE, account);
}

#[cfg(all(not(any(test, feature = "testing")), not(target_os = "macos")))]
fn os_forget(account: &str) {
    if let Some(tool) = crate::run_program::find("secret-tool") {
        let _ = crate::run_program::run(
            crate::run_program::Spec::new(tool).args(["clear", "service", SERVICE, "account", account]),
        );
    }
}

#[cfg(any(test, feature = "testing"))]
static TEST_KEY: Mutex<std::collections::BTreeMap<String, String>> = Mutex::new(std::collections::BTreeMap::new());

#[cfg(all(not(any(test, feature = "testing")), target_os = "macos"))]
fn os_get(account: &str) -> Result<Option<String>, String> {
    crate::macos_keychain::lookup(SERVICE, account)
}

#[cfg(all(not(any(test, feature = "testing")), target_os = "macos"))]
fn os_set(account: &str, text: &str) -> Result<(), String> {
    crate::macos_keychain::set(SERVICE, account, text)
        .map_err(|_| "the Keychain did not save the vault key".to_string())
}

#[cfg(all(not(any(test, feature = "testing")), not(target_os = "macos")))]
fn os_get(account: &str) -> Result<Option<String>, String> {
    let tool =
        crate::run_program::find("secret-tool").ok_or("secret-tool is not on this computer, so the vault is off")?;
    let out = crate::run_program::run(
        crate::run_program::Spec::new(tool).args(["lookup", "service", SERVICE, "account", account]).with_stderr(),
    )?;
    match (out.ok, out.code) {
        (true, _) => Ok(Some(out.stdout)),
        (false, Some(1)) if out.stdout.is_empty() && out.stderr.trim().is_empty() => Ok(None),
        _ => Err("Secret Service did not answer".to_string()),
    }
}

#[cfg(not(any(test, feature = "testing")))]
fn creation_lock(state: &Path) -> Result<std::fs::File, String> {
    std::fs::create_dir_all(state).map_err(|e| format!("cannot make the state folder: {e}"))?;
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(state.join("vault.lock"))
        .and_then(|f| f.lock().map(|_| f))
        .map_err(|e| format!("cannot take the vault lock: {e}"))
}

#[cfg(any(test, feature = "testing"))]
fn creation_lock(_state: &Path) -> Result<bool, String> {
    Ok(true)
}

#[cfg(all(not(any(test, feature = "testing")), not(target_os = "macos")))]
fn os_set(account: &str, text: &str) -> Result<(), String> {
    let tool =
        crate::run_program::find("secret-tool").ok_or("secret-tool is not on this computer, so the vault is off")?;
    let out = crate::run_program::run(
        crate::run_program::Spec::new(tool)
            .args(["store", "--label=whystack vault", "service", SERVICE, "account", account])
            .input(text),
    )?;
    if out.ok { Ok(()) } else { Err("Secret Service did not save the vault key".to_string()) }
}

const KEY_FILE: &str = "vault.key";

fn in_file(state: &Path) -> bool {
    crate::macos_keychain::is_off() || state.join(KEY_FILE).is_file()
}

fn load(state: &Path, account: &str) -> Result<Option<String>, String> {
    if !in_file(state) {
        return os_get(account);
    }
    let text = match std::fs::read_to_string(state.join(KEY_FILE)) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("cannot read the vault key file: {e}")),
    };
    let os = match os_get(account) {
        _ if crate::macos_keychain::is_off() => None,
        Ok(os) => os,
        Err(e) if os_store() => return Err(format!("cannot check the Keychain for a second vault key: {e}")),
        Err(_) => None,
    };
    if let Some(os) = os
        && os.trim() != text.trim()
    {
        return Err(format!(
            "{} and the Keychain hold two different vault keys for this state folder, so whystack opens neither",
            state.join(KEY_FILE).display()
        ));
    }
    Ok(Some(text))
}

fn save(state: &Path, account: &str, text: &str) -> Result<(), String> {
    if !in_file(state) {
        return os_set(account, text);
    }
    std::fs::create_dir_all(state).map_err(|e| format!("cannot make the state folder: {e}"))?;
    crate::safe_write::write(&state.join(KEY_FILE), text, Some(0o600))
        .map_err(|e| format!("cannot write the vault key file: {e}"))
}

fn stored(text: Option<String>) -> Result<Option<[u8; KEY_LEN]>, String> {
    text.map(|t| unhex(&t).and_then(|b| to_key(&b)).ok_or("the vault key is damaged".to_string())).transpose()
}

pub fn find_key(state: &Path) -> Result<Option<[u8; KEY_LEN]>, String> {
    let account = account_for(state);
    let mut cached = KEY.lock().unwrap_or_else(|p| p.into_inner());
    if let Some((held, key)) = cached.as_ref()
        && *held == account
    {
        return Ok(Some(*key));
    }
    let found = stored(load(state, &account)?)?;
    if let Some(key) = found {
        *cached = Some((account, key));
    }
    Ok(found)
}

pub fn key_for(state: &Path) -> Result<[u8; KEY_LEN], String> {
    if let Some(key) = find_key(state)? {
        return Ok(key);
    }
    let account = account_for(state);
    let _held = creation_lock(state)?;
    let key = match stored(load(state, &account)?)? {
        Some(key) => key,
        None => {
            let key = to_key(&random(KEY_LEN)?).ok_or("bad key length")?;
            save(state, &account, &hex(&key))?;
            if stored(load(state, &account)?)? != Some(key) {
                return Err("the vault key did not save".to_string());
            }
            key
        }
    };
    *KEY.lock().unwrap_or_else(|p| p.into_inner()) = Some((account, key));
    Ok(key)
}

pub fn off() -> bool {
    std::env::var("WHYSTACK_VAULT").is_ok_and(|v| v == "off")
}

pub fn key_exists(state: &Path) -> Result<bool, String> {
    if off() {
        return Ok(false);
    }
    load(state, &account_for(state)).map(|found| found.is_some())
}

pub fn stored_key(state: &Path) -> Result<bool, String> {
    if !in_file(state) && !os_store() {
        return Ok(false);
    }
    load(state, &account_for(state)).map(|found| found.is_some())
}

pub fn forget_key(state: &Path) {
    if off() {
        return;
    }
    let account = account_for(state);
    if crate::macos_keychain::is_off() {
        let _ = std::fs::remove_file(state.join(KEY_FILE));
    } else {
        os_forget(&account);
    }
    let mut cached = KEY.lock().unwrap_or_else(|p| p.into_inner());
    if cached.as_ref().is_some_and(|(held, _)| *held == account) {
        *cached = None;
    }
}

fn sealer(key: &[u8; KEY_LEN]) -> Result<LessSafeKey, String> {
    UnboundKey::new(&AES_256_GCM, key).map(LessSafeKey::new).map_err(|_| "bad vault key".to_string())
}

pub fn seal(key: &[u8; KEY_LEN], plain: &[u8]) -> Result<(Vec<u8>, Vec<u8>), String> {
    let nonce = random(NONCE_LEN)?;
    let mut data = plain.to_vec();
    let once = Nonce::try_assume_unique_for_key(&nonce).map_err(|_| "bad nonce")?;
    sealer(key)?.seal_in_place_append_tag(once, Aad::empty(), &mut data).map_err(|_| "cannot encrypt".to_string())?;
    Ok((nonce, data))
}

pub fn open(key: &[u8; KEY_LEN], nonce: &[u8], data: &[u8]) -> Result<Vec<u8>, String> {
    let once = Nonce::try_assume_unique_for_key(nonce).map_err(|_| "bad nonce")?;
    let mut data = data.to_vec();
    let plain = sealer(key)?
        .open_in_place(once, Aad::empty(), &mut data)
        .map_err(|_| "cannot decrypt: the vault key changed".to_string())?;
    Ok(plain.to_vec())
}

pub fn is_sealed(value: &serde_json::Value) -> bool {
    value.as_object().is_some_and(|m| m.len() == 1 && m.get("sealed").is_some_and(serde_json::Value::is_array))
}

pub fn seal_value(key: &[u8; KEY_LEN], value: &serde_json::Value) -> Result<serde_json::Value, String> {
    let (nonce, data) = seal(key, value.to_string().as_bytes())?;
    Ok(serde_json::json!({ "sealed": [hex(&nonce), hex(&data)] }))
}

pub fn open_value(key: &[u8; KEY_LEN], sealed: &serde_json::Value) -> Option<serde_json::Value> {
    let part = |i: usize| sealed["sealed"][i].as_str().and_then(unhex).unwrap_or_default();
    open(key, &part(0), &part(1)).ok().and_then(|plain| serde_json::from_slice(&plain).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seals_and_opens() {
        let key = to_key(&random(KEY_LEN).unwrap()).unwrap();
        let (n1, d1) = seal(&key, b"token").unwrap();
        let (n2, d2) = seal(&key, b"token").unwrap();
        assert_ne!(n1, n2);
        assert_ne!(d1, d2);
        assert_eq!(open(&key, &n1, &d1).unwrap(), b"token");
        let other = to_key(&random(KEY_LEN).unwrap()).unwrap();
        assert!(open(&other, &n1, &d1).is_err());
    }

    #[test]
    fn account_names_the_state_folder() {
        assert_ne!(account_for(Path::new("/a")), account_for(Path::new("/b")));
        assert!(account_for(Path::new("/a")).starts_with("state-"));
    }

    #[test]
    fn two_different_keys_open_neither() {
        let state = std::env::temp_dir().join(format!("whystack-vault-{}", std::process::id()));
        std::fs::create_dir_all(&state).unwrap();
        std::fs::write(state.join(KEY_FILE), random_hex(KEY_LEN).unwrap()).unwrap();
        os_set(&account_for(&state), &random_hex(KEY_LEN).unwrap()).unwrap();
        assert!(load(&state, &account_for(&state)).is_err());
        os_forget(&account_for(&state));
        assert!(load(&state, &account_for(&state)).unwrap().is_some());
        let _ = std::fs::remove_dir_all(&state);
    }

    #[test]
    fn one_key_per_state() {
        let a = key_for(Path::new("/vault-test")).unwrap();
        let b = key_for(Path::new("/vault-test")).unwrap();
        assert_eq!(a, b);
    }
}
