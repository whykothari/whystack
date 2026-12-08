pub use crate::macos_keychain::SetError;

#[cfg(any(test, feature = "testing"))]
static TEST: std::sync::Mutex<Option<std::collections::HashMap<(String, String), String>>> =
    std::sync::Mutex::new(None);

#[cfg(any(test, feature = "testing"))]
fn test<T>(f: impl FnOnce(&mut std::collections::HashMap<(String, String), String>) -> T) -> T {
    let mut held = TEST.lock().unwrap_or_else(|p| p.into_inner());
    f(held.get_or_insert_with(Default::default))
}

#[cfg(any(test, feature = "testing"))]
fn put(service: &str, account: &str, secret: &str) -> Result<(), String> {
    test(|s| s.insert((service.into(), account.into()), secret.into()));
    Ok(())
}

#[cfg(any(test, feature = "testing"))]
fn take(service: &str, account: &str) -> Option<String> {
    test(|s| s.get(&(service.into(), account.into())).cloned())
}

#[cfg(any(test, feature = "testing"))]
fn drop_row(service: &str, account: &str) {
    test(|s| s.remove(&(service.into(), account.into())));
}

#[cfg(not(any(test, feature = "testing")))]
fn put(service: &str, account: &str, secret: &str) -> Result<(), String> {
    let state = crate::whystack_folders::state_dir()?;
    let key = crate::encryption::key_for(&state)?;
    let (nonce, data) = crate::encryption::seal(&key, secret.as_bytes())?;
    let db = crate::database::open_in(&state)?;
    db.execute(
        "INSERT INTO secrets (service, account, nonce, data) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (service, account) DO UPDATE SET nonce = ?3, data = ?4",
        rusqlite::params![service, account, nonce, data],
    )
    .map_err(crate::database::err)?;
    Ok(())
}

#[cfg(not(any(test, feature = "testing")))]
fn take(service: &str, account: &str) -> Option<String> {
    let state = crate::whystack_folders::state_dir().ok()?;
    let db = crate::database::open_in(&state).ok()?;
    let (nonce, data): (Vec<u8>, Vec<u8>) = db
        .query_row(
            "SELECT nonce, data FROM secrets WHERE service = ?1 AND account = ?2",
            rusqlite::params![service, account],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .ok()?;
    let key = crate::encryption::find_key(&state).ok()??;
    String::from_utf8(crate::encryption::open(&key, &nonce, &data).ok()?).ok()
}

#[cfg(not(any(test, feature = "testing")))]
fn drop_row(service: &str, account: &str) {
    if let Ok(db) = crate::database::open() {
        let _ = db.execute(
            "DELETE FROM secrets WHERE service = ?1 AND account = ?2",
            rusqlite::params![service, account],
        );
    }
}

pub fn set(service: &str, account: &str, secret: &str) -> Result<(), SetError> {
    crate::macos_keychain::check_size(service, account, secret)?;
    put(service, account, secret).map_err(|e| {
        eprintln!("whystack: {e}");
        SetError::Failed
    })?;
    crate::macos_keychain::delete(service, account);
    Ok(())
}

pub fn get(service: &str, account: &str) -> Option<String> {
    if let Some(found) = take(service, account) {
        return Some(found);
    }
    let old = crate::macos_keychain::get(service, account)?;
    if put(service, account, &old).is_ok() && take(service, account).as_deref() == Some(&old) {
        crate::macos_keychain::delete(service, account);
    }
    Some(old)
}

pub fn delete(service: &str, account: &str) {
    drop_row(service, account);
    crate::macos_keychain::delete(service, account);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_an_old_keychain_item_once() {
        crate::macos_keychain::set("move-test", "a", "old").unwrap();
        assert_eq!(get("move-test", "a").as_deref(), Some("old"));
        assert_eq!(crate::macos_keychain::get("move-test", "a"), None);
        assert_eq!(get("move-test", "a").as_deref(), Some("old"));
        delete("move-test", "a");
        assert_eq!(get("move-test", "a"), None);
    }

    #[test]
    fn keeps_the_size_limit() {
        let long = "x".repeat(5000);
        assert_eq!(set("size-test", "a", &long), Err(SetError::TooLong));
    }
}
