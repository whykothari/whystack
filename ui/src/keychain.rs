//! Keeps a dev's username and code in the macOS Keychain, where AGENTS.md puts secrets.
//! The page checks the code against the hash in ui/web/devs.json. This hides the dev view only. It is not security.

use security_framework::passwords::{
    delete_generic_password, get_generic_password, set_generic_password,
};

const SERVICE: &str = "whystack-ui";
const ACCOUNT: &str = "dev-code";
const NOT_FOUND: i32 = -25300; // errSecItemNotFound
const MAX_FIELD: usize = 200;

/// The saved {"username","code"} object, or {} when this Mac has none.
pub fn get_json() -> Result<String, String> {
    match get_generic_password(SERVICE, ACCOUNT) {
        Ok(bytes) => Ok(String::from_utf8_lossy(&bytes).into_owned()),
        Err(e) if e.code() == NOT_FOUND => Ok("{}".to_string()),
        Err(e) => Err(format!("cannot read the Keychain: {e}")),
    }
}

/// Saves the body only when it is {"username","code"} with two short strings, so the Keychain never holds other data.
pub fn set_json(body: &str) -> Result<String, String> {
    let value: serde_json::Value =
        serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let field = |key: &str| {
        value
            .get(key)
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty() && s.len() <= MAX_FIELD)
            .ok_or(format!("{key} must be text of 1 to {MAX_FIELD} characters"))
    };
    let saved = serde_json::json!({ "username": field("username")?, "code": field("code")? });
    set_generic_password(SERVICE, ACCOUNT, saved.to_string().as_bytes())
        .map_err(|e| format!("cannot write to the Keychain: {e}"))?;
    Ok("{\"saved\":true}".to_string())
}

pub fn delete_json() -> Result<String, String> {
    match delete_generic_password(SERVICE, ACCOUNT) {
        Ok(()) => Ok("{\"removed\":true}".to_string()),
        Err(e) if e.code() == NOT_FOUND => Ok("{\"removed\":false}".to_string()),
        Err(e) => Err(format!("cannot change the Keychain: {e}")),
    }
}
