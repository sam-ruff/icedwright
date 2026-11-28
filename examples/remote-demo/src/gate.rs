//! The line the `load` task waits for, read from a Unix socket a test serves.

use std::future::Future;
use std::pin::Pin;

// --8<-- [start:load-task]
icedwright_probe::task_name! {
    /// Waits for the gate's line and returns it as the loaded item.
    pub Load: String;
}
// --8<-- [end:load-task]

/// The environment variable naming the gate's socket.
pub const GATE_VAR: &str = "REMOTE_DEMO_GATE";

/// A future the gate returns.
pub type GateFuture = Pin<Box<dyn Future<Output = Result<String, GateError>> + Send>>;

/// Why the gate gave no line.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GateError {
    /// No socket was named in the environment.
    #[error("no gate is configured")]
    NotConfigured,
    /// The socket could not be reached or read.
    #[error("the gate could not be read: {0}")]
    Io(String),
    /// The socket closed before a line arrived.
    #[error("the gate closed without a line")]
    Closed,
}

/// Where the `load` task's line comes from.
#[cfg_attr(test, mockall::automock)]
pub trait Gate: Send + Sync {
    /// Connects and reads one line.
    fn read_line(&self) -> GateFuture;
}

/// What a load shows: the line without its ending, or why it failed.
pub fn load(gate: &dyn Gate) -> impl Future<Output = String> + Send + 'static {
    let line = gate.read_line();
    async move {
        match line.await {
            Ok(line) => line.trim_end_matches(['\r', '\n']).to_owned(),
            Err(error) => format!("Load failed: {error}"),
        }
    }
}

/// A gate with no socket.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoGate;

impl Gate for NoGate {
    fn read_line(&self) -> GateFuture {
        Box::pin(async { Err(GateError::NotConfigured) })
    }
}

/// A gate reading from the Unix socket at a path.
#[cfg(unix)]
#[derive(Debug, Clone)]
pub struct UnixGate {
    path: std::path::PathBuf,
}

#[cfg(unix)]
impl UnixGate {
    /// A gate on the socket at `path`.
    #[must_use]
    pub fn new(path: impl Into<std::path::PathBuf>) -> Self {
        Self { path: path.into() }
    }
}

#[cfg(unix)]
impl Gate for UnixGate {
    fn read_line(&self) -> GateFuture {
        use tokio::io::AsyncBufReadExt;

        let path = self.path.clone();
        Box::pin(async move {
            let stream = tokio::net::UnixStream::connect(&path)
                .await
                .map_err(|error| GateError::Io(error.to_string()))?;
            let mut line = String::new();
            let read = tokio::io::BufReader::new(stream)
                .read_line(&mut line)
                .await
                .map_err(|error| GateError::Io(error.to_string()))?;
            if read == 0 {
                return Err(GateError::Closed);
            }
            Ok(line)
        })
    }
}

/// The gate named by [`GATE_VAR`], or [`NoGate`].
#[must_use]
pub fn from_env() -> Box<dyn Gate> {
    #[cfg(unix)]
    if let Some(path) = std::env::var_os(GATE_VAR) {
        return Box::new(UnixGate::new(path));
    }
    Box::new(NoGate)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run<T>(future: impl Future<Output = T>) -> T {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(future)
    }

    #[test]
    fn a_line_loads_without_its_ending() {
        let mut gate = MockGate::new();
        gate.expect_read_line()
            .times(1)
            .returning(|| Box::pin(async { Ok("Loaded\r\n".to_owned()) }));
        assert_eq!(run(load(&gate)), "Loaded");
    }

    #[test]
    fn an_unreachable_gate_says_so() {
        let mut gate = MockGate::new();
        gate.expect_read_line()
            .times(1)
            .returning(|| Box::pin(async { Err(GateError::Io("refused".to_owned())) }));
        assert_eq!(
            run(load(&gate)),
            "Load failed: the gate could not be read: refused"
        );
    }

    #[test]
    fn a_closed_gate_says_so() {
        let mut gate = MockGate::new();
        gate.expect_read_line()
            .times(1)
            .returning(|| Box::pin(async { Err(GateError::Closed) }));
        assert_eq!(
            run(load(&gate)),
            "Load failed: the gate closed without a line"
        );
    }

    #[test]
    fn no_gate_is_not_configured() {
        assert_eq!(run(load(&NoGate)), "Load failed: no gate is configured");
    }

    #[test]
    fn the_task_name_is_in_the_gate_module() {
        use icedwright_probe::TaskName;
        assert_eq!(Load::NAME, "remote_demo::gate::Load");
    }
}
