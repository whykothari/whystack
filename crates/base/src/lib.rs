mod files;
mod network;
mod process;
mod security;
mod state;

pub use files::{atomic, hash, jsonpath, tomlout};
pub use network::{script, web};
pub use process::{lanes, runner};
pub use security::{keychain, secrets, vault};
pub use state::{page, paths, store};

pub const TEST_BUILD: bool = cfg!(feature = "testing");

pub fn refuse_test_build(program: &str) -> bool {
    if TEST_BUILD {
        eprintln!("{program}: this build uses the test keychain. Build it again with cargo build.");
    }
    TEST_BUILD
}
