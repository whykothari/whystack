use crate::find_stack::root;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Mutex, MutexGuard};
use std::thread;
use whystack_base::run_program::{self, Spec};

mod git_files;
mod run_cli;
mod write_lock;
pub use git_files::*;
pub use run_cli::*;
pub use write_lock::*;

#[cfg(test)]
mod tests;
