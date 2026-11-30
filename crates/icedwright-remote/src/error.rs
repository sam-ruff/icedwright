//! The crate's one error type.

use std::path::PathBuf;
use std::process::ExitStatus;
use std::time::Duration;

use icedwright_protocol::{ErrorCode, Generation, ProtocolError, WindowOrdinal};

/// Why a remote call failed.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum RemoteError {
    /// An assertion or actionability check failed, or a locator could not be used.
    #[error(transparent)]
    Check(#[from] icedwright_check::CheckError),
    /// The peer answered with an error, or sent something unreadable.
    #[error(transparent)]
    Protocol(#[from] ProtocolError),
    /// The socket or the process failed.
    #[error(transparent)]
    Io(#[from] std::io::Error),
    /// JSON could not be written or read.
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    /// The app exited.
    #[error("the app exited with {status}{}", tail(stderr_tail))]
    AppExited {
        /// Its exit status.
        status: ExitStatus,
        /// The end of what it wrote to stderr, for launched apps.
        stderr_tail: String,
    },
    /// Nothing in the app moved for the whole wait.
    #[error(
        "the app made no progress for {idle:?} (last generation {}): its event loop may be \
         blocked, or its window hidden so it draws no frames",
        generation.0
    )]
    NoProgress {
        /// How long nothing moved.
        idle: Duration,
        /// The last generation seen.
        generation: Generation,
    },
    /// The window cannot take input yet.
    #[error("window not ready: {reason}")]
    NotReady {
        /// Why, as the probe said.
        reason: String,
    },
    /// Another client drives the window.
    #[error("another client is driving window {}", window.0)]
    Busy {
        /// The window.
        window: WindowOrdinal,
    },
    /// A launched app never opened its endpoint.
    #[error(
        "the endpoint did not accept within {waited:?} at {}; check the app was built with \
         icedwright-probe's `remote` feature, that it calls icedwright_probe::remote::run, and \
         that a release build has `remote-in-release`{}",
        socket.display(),
        tail(stderr_tail)
    )]
    NotListening {
        /// Where the socket was expected.
        socket: PathBuf,
        /// How long the launcher waited.
        waited: Duration,
        /// The end of the app's stderr.
        stderr_tail: String,
    },
    /// The call cannot be made here.
    #[error("{0}")]
    Refused(String),
    /// The call needs a transport this platform does not have yet.
    #[error(
        "{what} needs the endpoint's Unix socket transport; the Windows named-pipe transport \
         is planned for a milestone after \"Remote and MCP\""
    )]
    Unsupported {
        /// What was attempted, such as `connecting to an app`.
        what: &'static str,
    },
    /// Anything else.
    #[error(transparent)]
    Other(Box<dyn std::error::Error + Send + Sync>),
}

fn tail(stderr: &str) -> String {
    if stderr.trim().is_empty() {
        return String::new();
    }
    format!("; its stderr ended with:\n{stderr}")
}

impl RemoteError {
    /// Wraps any other error.
    pub fn other(error: impl std::error::Error + Send + Sync + 'static) -> Self {
        RemoteError::Other(Box::new(error))
    }

    /// The probe's error code, when this is an error reply.
    #[must_use]
    pub fn code(&self) -> Option<ErrorCode> {
        match self {
            RemoteError::Protocol(ProtocolError::Reply { code, .. }) => Some(*code),
            RemoteError::Busy { .. } => Some(ErrorCode::Busy),
            RemoteError::NotReady { .. } => Some(ErrorCode::NotReady),
            _ => None,
        }
    }

    /// Turns `busy` and `not_ready` replies into their own variants.
    pub(crate) fn from_reply(error: ProtocolError, window: WindowOrdinal) -> Self {
        match error {
            ProtocolError::Reply {
                code: ErrorCode::Busy,
                ..
            } => RemoteError::Busy { window },
            ProtocolError::Reply {
                code: ErrorCode::NotReady,
                message,
            } => RemoteError::NotReady { reason: message },
            other => RemoteError::Protocol(other),
        }
    }
}

/// The crate's result type.
pub type Result<T = (), E = RemoteError> = std::result::Result<T, E>;

/// Variants both crates share map onto each other; the rest are kept whole as the source of
/// `icedwright::Error::Other`.
#[cfg(feature = "icedwright")]
impl From<RemoteError> for icedwright::Error {
    fn from(error: RemoteError) -> Self {
        match error {
            RemoteError::Check(error) => icedwright::Error::Check(error),
            RemoteError::Protocol(error) => icedwright::Error::Protocol(error),
            RemoteError::Io(error) => icedwright::Error::Io(error),
            RemoteError::Json(error) => icedwright::Error::Json(error),
            other => icedwright::Error::other(other),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replies_fold_into_their_own_variants() {
        let busy = RemoteError::from_reply(
            ProtocolError::Reply {
                code: ErrorCode::Busy,
                message: String::new(),
            },
            WindowOrdinal(2),
        );
        assert!(matches!(
            busy,
            RemoteError::Busy {
                window: WindowOrdinal(2)
            }
        ));
        assert_eq!(busy.code(), Some(ErrorCode::Busy));
        let stale = RemoteError::from_reply(
            ProtocolError::Reply {
                code: ErrorCode::Stale,
                message: "moved".to_owned(),
            },
            WindowOrdinal(0),
        );
        assert_eq!(stale.code(), Some(ErrorCode::Stale));
        assert_eq!(stale.to_string(), "stale: moved");
    }

    #[cfg(feature = "icedwright")]
    #[test]
    fn converts_into_the_harness_error() {
        let io: icedwright::Error =
            RemoteError::Io(std::io::Error::from(std::io::ErrorKind::BrokenPipe)).into();
        assert!(matches!(io, icedwright::Error::Io(_)));
        let protocol: icedwright::Error = RemoteError::Protocol(ProtocolError::Reply {
            code: ErrorCode::Stale,
            message: "moved".to_owned(),
        })
        .into();
        assert!(matches!(protocol, icedwright::Error::Protocol(_)));
        let busy: icedwright::Error = RemoteError::Busy {
            window: WindowOrdinal(1),
        }
        .into();
        assert_eq!(busy.to_string(), "another client is driving window 1");
        let icedwright::Error::Other(source) = busy else {
            panic!("expected Other, got {busy:?}");
        };
        assert!(matches!(
            source.downcast_ref::<RemoteError>(),
            Some(RemoteError::Busy { .. })
        ));
    }

    #[test]
    fn no_progress_names_the_generation() {
        let error = RemoteError::NoProgress {
            idle: Duration::from_secs(30),
            generation: Generation(7),
        };
        assert!(error.to_string().contains("last generation 7"));
    }
}
