//! [`ExploreError`]: why exploration stopped.

use std::fmt;
use std::path::PathBuf;

use crate::report::ExploreFailure;

/// Why an exploration did not pass. Its `Debug` output is the full report, because libtest
/// prints a returned error with `{:?}`.
#[derive(thiserror::Error)]
#[non_exhaustive]
pub enum ExploreError {
    /// A sequence broke an invariant; the report holds the shrunk sequence and its seed.
    #[error("{0}")]
    Failed(Box<ExploreFailure>),
    /// A seed variable that does not parse.
    #[error(
        "{variable}={value:?} is not a seed; expected 0x followed by up to sixteen hex digits, or random"
    )]
    BadSeed {
        /// The variable.
        variable: &'static str,
        /// Its value.
        value: String,
    },
    /// The test thread has no name to derive a seed from, as under a custom harness.
    #[error("the test thread has no name to derive a seed from; give one with Explore::name")]
    NoTestName,
    /// The launch closure failed, so no case could run.
    #[error("the app did not start: {0}")]
    Launch(icedwright::Error),
    /// A regressions file that could not be read.
    #[error("the regressions file {path} could not be read: {reason}")]
    Regressions {
        /// The file.
        path: PathBuf,
        /// What was wrong with it.
        reason: String,
    },
    /// proptest gave up, for example when every generated case was rejected.
    #[error("exploration was aborted: {0}")]
    Aborted(String),
}

impl fmt::Debug for ExploreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self}")?;
        let mut source = std::error::Error::source(self);
        while let Some(cause) = source {
            write!(f, "\n  caused by: {cause}")?;
            source = cause.source();
        }
        Ok(())
    }
}

impl From<ExploreError> for icedwright::Error {
    fn from(error: ExploreError) -> Self {
        icedwright::Error::other(error)
    }
}
