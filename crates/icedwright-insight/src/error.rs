//! The one error type for the crate. It is `Clone` so a tool can carry it in its messages.

/// Why a trace, a test run or a coverage file could not be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum InsightError {
    /// A file could not be read.
    #[error("{path}: {reason}")]
    Io {
        /// The file.
        path: String,
        /// Why.
        reason: String,
    },
    /// The trace could not be read, including one from a newer icedwright.
    #[error("{0}")]
    Trace(String),
    /// A coverage file could not be read.
    #[error("{0}")]
    Coverage(String),
    /// The workspace's tests could not be listed or run.
    #[error("{0}")]
    Runner(String),
}

impl From<icedwright_trace::TraceError> for InsightError {
    fn from(error: icedwright_trace::TraceError) -> Self {
        InsightError::Trace(error.to_string())
    }
}
