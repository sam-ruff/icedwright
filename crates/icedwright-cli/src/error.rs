//! The one error type for the commands.

use std::path::PathBuf;

use icedwright::snapshot::review::ReviewError;

/// Why a command failed.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum CliError {
    /// A file, directory or child process.
    #[error(transparent)]
    Io(#[from] std::io::Error),
    /// A file that should exist does not.
    #[error("{} does not exist", .0.display())]
    NotFound(PathBuf),
    /// A coverage file that could not be read.
    #[error("{}: {reason}", path.display())]
    BadCoverage {
        /// The file.
        path: PathBuf,
        /// What was wrong with it.
        reason: String,
    },
    /// Nothing to merge.
    #[error("no coverage files under {}; run the tests with ICEDWRIGHT_COVERAGE=1", .0.display())]
    NoCoverage(PathBuf),
    /// Accepting or rejecting a snapshot.
    #[error(transparent)]
    Review(#[from] ReviewError),
    /// Some snapshots were refused or failed; each was reported as it happened.
    #[error("{0} snapshot(s) could not be reviewed")]
    ReviewIncomplete(usize),
    /// Studio exited with an error.
    #[error("icedwright-studio exited with code {0}")]
    Studio(i32),
    /// Studio could not be started.
    #[error("could not start {}: {source}; set ICEDWRIGHT_STUDIO or put icedwright-studio on PATH", program.display())]
    StudioMissing {
        /// The program tried.
        program: PathBuf,
        /// Why it did not start.
        source: std::io::Error,
    },
    /// A feature that is not built yet.
    #[error("{0}")]
    NotBuilt(&'static str),
}
