use ring::digest::{SHA1_FOR_LEGACY_USE_ONLY, SHA256, digest};

use crate::encryption::hex;

pub fn sha1(bytes: &[u8]) -> String {
    hex(digest(&SHA1_FOR_LEGACY_USE_ONLY, bytes).as_ref())
}

pub fn sha256(bytes: &[u8]) -> String {
    hex(digest(&SHA256, bytes).as_ref())
}

pub fn hash_of(text: &Option<String>) -> Option<String> {
    text.as_ref().map(|t| sha256(t.as_bytes()))
}

pub fn file_sha1(path: &std::path::Path) -> Option<String> {
    std::fs::read(path).ok().map(|b| sha1(&b))
}

pub struct Sha256Writer(ring::digest::Context);

impl Default for Sha256Writer {
    fn default() -> Self {
        Self(ring::digest::Context::new(&SHA256))
    }
}

impl std::io::Write for Sha256Writer {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.update(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Sha256Writer {
    pub fn finish(self) -> String {
        hex(self.0.finish().as_ref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_shasum() {
        assert_eq!(sha1(b"abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(sha256(b"").len(), 64);
    }
}
