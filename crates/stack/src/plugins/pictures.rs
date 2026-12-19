use crate::find_stack::stack;
use crate::registry::{HOOKS, PLUGINS};
use crate::stack_files::no_links;
use std::fs;

pub const PICTURE_PATH: &str = "/stack-pictures/";
const MAX_PICTURE: u64 = 10 * 1024 * 1024;
const TYPES: [(&str, &str); 6] = [
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
    ("svg", "image/svg+xml"),
];

fn looks_like(ext: &str, bytes: &[u8]) -> bool {
    match ext {
        "png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "jpg" | "jpeg" => bytes.starts_with(&[0xFF, 0xD8, 0xFF]),
        "gif" => bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a"),
        "webp" => bytes.len() > 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP",
        "svg" => std::str::from_utf8(bytes).is_ok_and(|t| t.contains("<svg")),
        _ => false,
    }
}

pub fn picture_path_ok(path: &str) -> Option<&'static str> {
    let parts: Vec<&str> = path.split('/').collect();
    let safe = |part: &&str| {
        !part.is_empty()
            && !part.starts_with('.')
            && part.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
    };
    if parts.len() < 3 || !parts.iter().all(safe) || !["mods", PLUGINS, HOOKS].contains(&parts[0]) {
        return None;
    }
    let ext = parts.last()?.rsplit_once('.')?.1.to_ascii_lowercase();
    TYPES.iter().find(|(e, _)| *e == ext).map(|(_, kind)| *kind)
}

pub fn picture(url_path: &str) -> Option<(&'static str, Vec<u8>)> {
    let path = url_path.strip_prefix(PICTURE_PATH)?;
    let kind = picture_path_ok(path)?;
    let full = stack().ok()?.join(path);
    no_links(&full).ok()?;
    let meta = fs::metadata(&full).ok()?;
    if !meta.is_file() || meta.len() > MAX_PICTURE {
        return None;
    }
    let bytes = fs::read(&full).ok()?;
    let ext = path.rsplit_once('.')?.1.to_ascii_lowercase();
    looks_like(&ext, &bytes).then_some((kind, bytes))
}

#[cfg(test)]
mod tests {
    use super::picture_path_ok;

    #[test]
    fn takes_only_pictures_in_plugin_folders() {
        assert_eq!(picture_path_ok("mods/blast-radius/screenshots/pane.png"), Some("image/png"));
        assert_eq!(picture_path_ok("plugins/apify/logo.SVG"), Some("image/svg+xml"));
        assert_eq!(picture_path_ok("mods/blast-radius/../../secret.png"), None);
        assert_eq!(picture_path_ok("roles/core/core/x.png"), None);
        assert_eq!(picture_path_ok("mods/blast-radius/README.md"), None);
        assert_eq!(picture_path_ok("mods/x.png"), None);
    }
}
