use crate::transport::{LOOPBACK, PAGE_NAME};
use std::path::PathBuf;
use std::sync::OnceLock;
use whystack_base::{encryption, safe_write, whystack_folders};
use whystack_stack::find_stack;

pub static TOKEN: OnceLock<String> = OnceLock::new();
pub static IPV6: OnceLock<bool> = OnceLock::new();

pub fn saved_token() -> Option<String> {
    let file = whystack_folders::state_dir().ok()?.join(token_name());
    let text = std::fs::read_to_string(file).ok()?;
    let token = text.trim();
    is_token(token).then(|| token.to_string())
}

pub fn is_token(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn new_token() -> Result<String, String> {
    encryption::random_hex(32)
}

pub fn token() -> &'static str {
    TOKEN.get().map(String::as_str).unwrap_or("")
}

pub fn page_host() -> &'static str {
    if IPV6.get().copied().unwrap_or(false) {
        PAGE_NAME
    } else {
        LOOPBACK
    }
}

pub fn token_name() -> String {
    format!("ui-token-{}", port())
}

pub fn port() -> u16 {
    whystack_base::page_settings::port()
}

pub fn save_token() -> Result<PathBuf, String> {
    let token = TOKEN.get().ok_or("the page secret is not made yet")?;
    let dir = whystack_folders::state_dir()?;
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("cannot make {}: {e}", find_stack::short(&dir)))?;
    let url = format!("http://{}:{}/#token={token}", page_host(), port());
    let page = format!(
        "<!doctype html>\n<meta charset=\"utf-8\">\n<meta http-equiv=\"refresh\" content=\"0;url={url}\">\n\
         <title>whystack</title>\n<p><a href=\"{url}\">Open whystack-ui</a></p>\n"
    );
    let opener = dir.join(format!("ui-open-{}.html", port()));
    for (file, text) in [
        (dir.join(token_name()), format!("{token}\n")),
        (opener.clone(), page),
    ] {
        safe_write::write(&file, text, Some(0o600))
            .map_err(|e| format!("cannot write {}: {e}", find_stack::short(&file)))?;
    }
    Ok(opener)
}

pub fn same_secret(given: &str, token: &str) -> bool {
    given.len() == token.len()
        && given
            .bytes()
            .zip(token.bytes())
            .fold(0u8, |acc, (a, b)| acc | (a ^ b))
            == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kept_secret_is_64_hex() {
        assert!(is_token(&new_token().unwrap()));
        assert!(!is_token(""));
        assert!(!is_token(&"a".repeat(63)));
        assert!(!is_token(&"g".repeat(64)));
    }
}
