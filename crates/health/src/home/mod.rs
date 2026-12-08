use std::fs;
use std::path::Path;

pub mod make_home;
pub mod move_old_layout;
pub mod remove_leftovers;
pub mod remove_whystack;

pub(crate) fn remove_path(path: &Path) -> std::io::Result<()> {
    if path.is_dir() { fs::remove_dir_all(path) } else { fs::remove_file(path) }
}
