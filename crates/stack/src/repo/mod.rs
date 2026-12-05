use whystack_base::run_program::{self, Spec};
use crate::setup::root;
use serde_json::{Value, json};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Mutex, MutexGuard};
use std::thread;

mod cli;
mod git;
mod lock;
pub use cli::*;
pub use git::*;
pub use lock::*;

#[cfg(test)]
mod tests;
