//! The workspace's tests, listed and run headed from studio through `cargo nextest`, the way
//! Playwright's UI mode lists and runs a project's tests. Studio shows the exact command it
//! runs, and reads each test's outcome from nextest's own status lines. The commands and the
//! reading of nextest's output are `icedwright_insight::runner`'s, shared with
//! `cargo icedwright tests`.

use std::path::PathBuf;
use std::process::Stdio;

use futures::future::BoxFuture;
use futures::stream::BoxStream;
use futures::{FutureExt as _, StreamExt as _};
use icedwright_insight::InsightError;
use tokio::io::{AsyncBufReadExt as _, BufReader};

pub use icedwright_insight::runner::{
    OutputReader, RunEvent, RunRequest, TestCase, command_line, list_args, output_heading,
    parse_list, parse_status, run_args,
};

use crate::error::StudioError;

/// Lists and runs the workspace's tests.
#[cfg_attr(test, mockall::automock)]
pub trait TestRunner: Send + Sync {
    /// Every test in the workspace.
    fn list(&self) -> BoxFuture<'static, Result<Vec<TestCase>, StudioError>>;
    /// Runs `request` headed, reporting each test as it ends.
    fn run(&self, request: RunRequest) -> BoxStream<'static, RunEvent>;
}

/// Runs `cargo nextest` in the workspace, with headed tests connecting to studio's socket
/// under `runtime_dir`.
#[derive(Debug, Clone)]
pub struct NextestRunner {
    workspace: PathBuf,
    runtime_dir: Option<PathBuf>,
}

impl NextestRunner {
    /// A runner for the workspace at `workspace`.
    #[must_use]
    pub fn new(workspace: PathBuf, runtime_dir: Option<PathBuf>) -> Self {
        Self {
            workspace,
            runtime_dir,
        }
    }

    fn cargo(&self) -> tokio::process::Command {
        let mut command = tokio::process::Command::new("cargo");
        command.current_dir(&self.workspace).stdin(Stdio::null());
        if let Some(dir) = &self.runtime_dir {
            command.env("XDG_RUNTIME_DIR", dir);
        }
        command
    }
}

fn spawn_error(error: &std::io::Error) -> InsightError {
    InsightError::Runner(format!("cargo could not start: {error}"))
}

impl TestRunner for NextestRunner {
    fn list(&self) -> BoxFuture<'static, Result<Vec<TestCase>, StudioError>> {
        let mut command = self.cargo();
        command.args(list_args());
        async move {
            let output = command.output().await.map_err(|e| spawn_error(&e))?;
            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                let last = stderr.lines().rev().find(|l| !l.trim().is_empty());
                return Err(StudioError::Runner(format!(
                    "cargo nextest list failed: {}",
                    last.unwrap_or("no output; is cargo-nextest installed?")
                )));
            }
            Ok(parse_list(&output.stdout)?)
        }
        .boxed()
    }

    fn run(&self, request: RunRequest) -> BoxStream<'static, RunEvent> {
        let (env, args) = run_args(&request);
        let mut command = self.cargo();
        // Dropping the stream, as Stop does, drops the child, which kills the run.
        command
            .envs(env)
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let (sender, receiver) = futures::channel::mpsc::unbounded();
        let run = async move {
            let mut child = match command.spawn() {
                Ok(child) => child,
                Err(error) => {
                    let _ = sender.unbounded_send(RunEvent::Failed(spawn_error(&error)));
                    return;
                }
            };
            let stdout = child.stdout.take().map(|out| BufReader::new(out).lines());
            let stderr = child.stderr.take().map(|err| BufReader::new(err).lines());
            let (mut stdout, mut stderr) = (stdout, stderr);
            let mut reader = OutputReader::default();
            loop {
                let line = tokio::select! {
                    Some(Ok(Some(line))) = async {
                        match stdout.as_mut() { Some(s) => Some(s.next_line().await), None => None }
                    } => line,
                    Some(Ok(Some(line))) = async {
                        match stderr.as_mut() { Some(s) => Some(s.next_line().await), None => None }
                    } => line,
                    else => break,
                };
                for event in reader.read(&line) {
                    let _ = sender.unbounded_send(event);
                }
            }
            let event = match child.wait().await {
                Ok(status) => RunEvent::Finished {
                    success: status.success(),
                },
                Err(error) => RunEvent::Failed(InsightError::Runner(error.to_string())),
            };
            let _ = sender.unbounded_send(event);
        };
        futures::stream::once(run)
            .filter_map(|()| async { None })
            .chain(receiver)
            .boxed()
    }
}
