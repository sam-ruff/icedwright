//! The one error type for studio. It is `Clone` so it can travel in messages.

/// Why something studio tried did not work.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum StudioError {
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
    /// The running app could not be reached or answered with an error.
    #[error("{0}")]
    Remote(String),
    /// A headed test's connection failed.
    #[error("{0}")]
    Headed(String),
    /// A snapshot could not be accepted or rejected.
    #[error("{0}")]
    Review(String),
    /// A coverage file could not be read.
    #[error("{0}")]
    Coverage(String),
    /// The workspace's tests could not be listed or run.
    #[error("{0}")]
    Runner(String),
    /// A file dialog or the file manager failed.
    #[error("{0}")]
    Desktop(String),
    /// A part of studio that is not built yet.
    #[error("{0}")]
    NotBuilt(&'static str),
}

impl From<icedwright_trace::TraceError> for StudioError {
    fn from(error: icedwright_trace::TraceError) -> Self {
        StudioError::Trace(error.to_string())
    }
}

impl From<icedwright_insight::InsightError> for StudioError {
    fn from(error: icedwright_insight::InsightError) -> Self {
        use icedwright_insight::InsightError;
        match error {
            InsightError::Io { path, reason } => StudioError::Io { path, reason },
            InsightError::Trace(reason) => StudioError::Trace(reason),
            InsightError::Coverage(reason) => StudioError::Coverage(reason),
            InsightError::Runner(reason) => StudioError::Runner(reason),
            other => StudioError::Trace(other.to_string()),
        }
    }
}

impl From<icedwright_remote::RemoteError> for StudioError {
    fn from(error: icedwright_remote::RemoteError) -> Self {
        StudioError::Remote(error.to_string())
    }
}
