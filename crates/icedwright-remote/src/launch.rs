//! Starting an app with the endpoint on and waiting until it listens.
//!
//! The probe writes `icedwright-remote: listening on <path>` to stderr once its socket
//! accepts, or `icedwright-remote: refused: <reason>`. The launcher reads the app's stderr on
//! a thread, so waiting for readiness is waiting for that line, and the last lines are kept
//! for error messages. Only the Unix socket transport exists so far; elsewhere a launch is
//! [`RemoteError::Unsupported`].

use std::collections::VecDeque;
use std::path::PathBuf;
use std::process::Child;
use std::sync::{Arc, Mutex, PoisonError};

#[cfg(unix)]
mod unix;

#[cfg(unix)]
pub(crate) use unix::{spawn, wait_exit};

/// The end of an app's stderr.
pub(crate) type Tail = Arc<Mutex<VecDeque<String>>>;

/// A launched app. Where nothing can be launched yet the type cannot be built.
#[derive(Debug)]
pub(crate) struct Launched {
    pub child: Child,
    pub stderr: Tail,
    pub socket: PathBuf,
    #[cfg(not(unix))]
    pub unbuildable: std::convert::Infallible,
}

pub(crate) fn tail(stderr: &Tail) -> String {
    let lines = stderr.lock().unwrap_or_else(PoisonError::into_inner);
    lines.iter().cloned().collect::<Vec<_>>().join("\n")
}

pub(crate) fn kill(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(not(unix))]
pub(crate) fn spawn(
    _: std::process::Command,
    _: &crate::config::RemoteConfig,
) -> crate::error::Result<Launched> {
    Err(crate::error::RemoteError::Unsupported {
        what: "launching an app",
    })
}

#[cfg(not(unix))]
pub(crate) fn wait_exit(
    launched: Launched,
    _: std::time::Duration,
) -> crate::error::Result<std::process::ExitStatus> {
    match launched.unbuildable {}
}

#[cfg(all(test, not(unix)))]
mod tests {
    use super::*;

    #[test]
    fn launching_says_which_transport_is_missing() {
        let launched = spawn(
            std::process::Command::new("app"),
            &crate::config::RemoteConfig::default(),
        );
        let message = launched.err().map(|e| e.to_string()).unwrap_or_default();
        assert!(message.starts_with("launching an app needs"), "{message}");
        assert!(message.contains("named-pipe"), "{message}");
    }
}
