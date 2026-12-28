#[cfg(any(test, feature = "testing"))]
use crate::macos_keychain::test_store;

#[cfg(any(test, feature = "testing"))]
pub const REFUSED: &str = "refused-in-tests";

#[cfg(any(test, feature = "testing"))]
fn put(service: &str, account: &str, secret: &str) -> Result<(), String> {
    if account == REFUSED {
        return Err("the store refuses this account".into());
    }
    test_store(|s| s.insert((format!("db:{service}"), account.into()), secret.into()));
    Ok(())
}

#[cfg(any(test, feature = "testing"))]
fn take(service: &str, account: &str) -> Result<Option<String>, String> {
    Ok(test_store(|s| s.get(&(format!("db:{service}"), account.into())).cloned()))
}

#[cfg(any(test, feature = "testing"))]
fn drop_row(service: &str, account: &str) {
    test_store(|s| s.remove(&(format!("db:{service}"), account.into())));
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
fn take(service: &str, account: &str) -> Result<Option<String>, String> {
    let state = crate::whystack_folders::state_dir()?;
    let db = crate::database::open_in(&state)?;
    Ok(read_row(&state, &db, service, account))
}

#[cfg(not(any(test, feature = "testing")))]
fn read_row(state: &std::path::Path, db: &rusqlite::Connection, service: &str, account: &str) -> Option<String> {
    let (nonce, data): (Vec<u8>, Vec<u8>) = db
        .query_row(
            "SELECT nonce, data FROM secrets WHERE service = ?1 AND account = ?2",
            rusqlite::params![service, account],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .ok()?;
    let key = crate::encryption::find_key(state).ok()??;
    String::from_utf8(crate::encryption::open(&key, &nonce, &data).ok()?).ok()
}

#[cfg(not(any(test, feature = "testing")))]
fn drop_row(service: &str, account: &str) {
    if let Ok(db) = crate::database::open() {
        let _ =
            db.execute("DELETE FROM secrets WHERE service = ?1 AND account = ?2", rusqlite::params![service, account]);
    }
}

pub fn set(service: &str, account: &str, secret: &str) -> Result<(), String> {
    put(service, account, secret)?;
    crate::macos_keychain::delete(service, account);
    Ok(())
}

pub fn get(service: &str, account: &str) -> Result<Option<String>, String> {
    let found = take(service, account);
    if let Ok(Some(_)) = found {
        return found;
    }
    let Some(old) = crate::macos_keychain::get(service, account) else {
        return found;
    };
    if put(service, account, &old).is_ok() && take(service, account).is_ok_and(|t| t.as_ref() == Some(&old)) {
        crate::macos_keychain::delete(service, account);
    }
    Ok(Some(old))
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
        assert_eq!(get("move-test", "a").unwrap().as_deref(), Some("old"));
        assert_eq!(crate::macos_keychain::get("move-test", "a"), None);
        assert_eq!(get("move-test", "a").unwrap().as_deref(), Some("old"));
        delete("move-test", "a");
        assert_eq!(get("move-test", "a"), Ok(None));
    }

    #[test]
    fn keeps_a_long_secret() {
        let long = "x".repeat(5000);
        set("size-test", "a", &long).unwrap();
        assert_eq!(get("size-test", "a").unwrap(), Some(long));
    }
}
