pub mod atomic;
pub mod hash;
pub mod jsonpath;
pub mod keychain;
pub mod lanes;
pub mod page;
pub mod paths;
pub mod runner;
pub mod script;
pub mod secrets;
pub mod store;
pub mod tomlout;
pub mod vault;
pub mod web;

pub const TEST_BUILD: bool = cfg!(feature = "testing");

pub fn refuse_test_build(program: &str) -> bool {
    if TEST_BUILD {
        eprintln!("{program}: this build uses the test keychain. Build it again with cargo build.");
    }
    TEST_BUILD
}
