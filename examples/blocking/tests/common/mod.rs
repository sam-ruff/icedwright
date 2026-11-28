//! The harness every `blocking` suite starts from, reading files seeded in a temporary
//! directory.

use std::path::Path;

use blocking::{Blocking, Message};
use icedwright::prelude::*;
use tempfile::TempDir;

/// A fresh directory holding the three files the app reads.
pub fn seeded_dir() -> icedwright::Result<TempDir> {
    let dir = tempfile::tempdir()?;
    blocking::seed(dir.path())?;
    Ok(dir)
}

/// The app at boot, reading from `dir`.
pub fn harness(
    dir: &Path,
) -> icedwright::Result<Harness<impl TestProgram<State = Blocking, Message = Message>>> {
    Harness::new(blocking::program(dir.to_path_buf()))
}
