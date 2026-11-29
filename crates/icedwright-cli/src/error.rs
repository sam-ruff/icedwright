//! The one error type for the commands, and the exit code each error gives.

use std::path::PathBuf;

use icedwright::snapshot::review::ReviewError;
use icedwright_insight::InsightError;

/// The exit code of a command that could not do what it was asked.
pub const FAILURE: u8 = 1;
/// The exit code of `tests run` when the run ended and some test failed.
pub const TESTS_FAILED: u8 = 3;
/// The exit code of `trace query` when the locator does not parse.
pub const BAD_LOCATOR: u8 = 4;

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
    /// A file that could not be read as a trace.
    #[error("{} is not a trace this cargo icedwright can read: {reason}", path.display())]
    NotATrace {
        /// The file.
        path: PathBuf,
        /// What the reader said.
        reason: String,
    },
    /// A step number outside the trace.
    #[error("the trace has no step {step}; its {count} steps are numbered from 1")]
    NoSuchStep {
        /// The step asked for.
        step: usize,
        /// How many steps the trace has.
        count: usize,
    },
    /// A step that kept no frame of the kind asked for.
    #[error("step {step} kept no frame {frame} it, so there is nothing to write")]
    NoFrame {
        /// The step.
        step: usize,
        /// `before` or `after`.
        frame: &'static str,
    },
    /// A typed locator that does not parse.
    #[error("{locator:?} does not parse as a locator: {reason}")]
    BadLocator {
        /// The text.
        locator: String,
        /// The parser's words.
        reason: String,
    },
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
    /// Cargo could not be started.
    #[error("could not start cargo: {0}")]
    CargoMissing(std::io::Error),
    /// `cargo nextest list` failed.
    #[error("cargo nextest list failed: {0}")]
    ListFailed(String),
    /// No test matched the filter.
    #[error("no test matches {0:?}; cargo icedwright tests list shows every test")]
    NoTests(String),
    /// The run ended with some test failing.
    #[error("{0} test(s) failed")]
    TestsFailed(usize),
    /// Nextest failed without any test failing, such as when the tests do not compile.
    #[error("cargo nextest run exited with code {0} and no test failed; its output is above")]
    RunFailed(i32),
    /// A trace, run or coverage file the shared model could not read.
    #[error(transparent)]
    Insight(#[from] InsightError),
    /// JSON output could not be written.
    #[error("could not write JSON: {0}")]
    Json(#[from] serde_json::Error),
    /// A feature that is not built yet.
    #[error("{0}")]
    NotBuilt(&'static str),
}

impl CliError {
    /// The process exit code for this error.
    #[must_use]
    pub fn exit_code(&self) -> u8 {
        match self {
            CliError::TestsFailed(_) => TESTS_FAILED,
            CliError::BadLocator { .. } => BAD_LOCATOR,
            _ => FAILURE,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_failed_tests_and_bad_locators_have_their_own_codes() {
        assert_eq!(CliError::TestsFailed(2).exit_code(), 3);
        let bad = CliError::BadLocator {
            locator: "role=".to_owned(),
            reason: "expected a role".to_owned(),
        };
        assert_eq!(bad.exit_code(), 4);
        assert_eq!(CliError::RunFailed(101).exit_code(), 1);
        assert_eq!(CliError::NoSuchStep { step: 9, count: 3 }.exit_code(), 1);
        assert_eq!(
            CliError::NoSuchStep { step: 9, count: 3 }.to_string(),
            "the trace has no step 9; its 3 steps are numbered from 1"
        );
    }
}
