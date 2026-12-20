mod files;
mod network;
mod process;
mod security;
mod state;

pub use files::{config_text, file_hash, json_paths, run_lock, safe_write, shell_text, toml_text};
pub use network::{install_script, web_request};
pub use process::{job_queue, run_program, terminal};
pub use security::{encryption, macos_keychain, secret_store};
pub use state::{database, page_settings, purge_lock, whystack_folders};

pub const TEST_BUILD: bool = cfg!(feature = "testing");

pub fn refuse_test_build(program: &str) -> bool {
    if TEST_BUILD {
        eprintln!("{program}: this build uses the test keychain. Build it again with cargo build.");
    }
    TEST_BUILD
}
