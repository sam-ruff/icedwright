//! The workspace's tests, listed and run headed from studio through `cargo nextest`, the way
//! Playwright's UI mode lists and runs a project's tests. Studio shows the exact command it
//! runs, and reads each test's outcome from nextest's own status lines.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::Stdio;

use futures::future::BoxFuture;
use futures::stream::BoxStream;
use futures::{FutureExt as _, StreamExt as _};
use serde::Deserialize;
use tokio::io::{AsyncBufReadExt as _, BufReader};

use crate::error::StudioError;

/// One test in the workspace.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TestCase {
    /// The nextest binary it is in, such as `examples-todo::first_test`.
    pub binary: String,
    /// Its name inside the binary, such as `adds_an_item`.
    pub name: String,
}

impl TestCase {
    /// A test in `binary` called `name`.
    #[must_use]
    pub fn new(binary: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            binary: binary.into(),
            name: name.into(),
        }
    }

    /// The binary and the name, as nextest prints them.
    #[must_use]
    pub fn id(&self) -> String {
        format!("{} {}", self.binary, self.name)
    }

    /// Whether a headed test reporting itself as `path` is this one: the harness names a
    /// test by its function, and nextest by its module path inside the binary.
    #[must_use]
    pub fn is(&self, path: &str) -> bool {
        let last = |s: &str| s.rsplit("::").next().unwrap_or(s).to_owned();
        last(&self.name) == last(path)
    }
}

/// What to run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunRequest {
    /// The tests; every test in the workspace when empty.
    pub tests: Vec<TestCase>,
    /// Whether each test pauses before its first step.
    pub step: bool,
}

/// What a run reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunEvent {
    /// A test ended.
    Ended {
        /// The test.
        test: TestCase,
        /// Whether it passed.
        passed: bool,
    },
    /// The run ended.
    Finished {
        /// Whether every test passed.
        success: bool,
    },
    /// A line cargo or a test printed, on stdout or stderr: the test's own when nextest
    /// prints it under that test's heading, the run's otherwise, such as a compile error.
    Output {
        /// The test it belongs to, if any.
        test: Option<TestCase>,
        /// The line.
        line: String,
    },
    /// The run could not start, or nextest failed outside any test.
    Failed(StudioError),
}

/// The test whose captured output a nextest heading introduces, such as
/// `--- STDERR:              examples-todo::first_test adds_an_item ---`.
#[must_use]
pub fn output_heading(line: &str) -> Option<TestCase> {
    let inner = line.trim().strip_prefix("--- ")?.strip_suffix(" ---")?;
    let (_, rest) = inner.split_once(':')?;
    let mut words = rest.split_whitespace();
    let binary = words.next()?;
    let name = words.next()?;
    Some(TestCase::new(binary, name))
}

/// Follows nextest's output, telling which test each line belongs to.
#[derive(Debug, Default)]
pub struct OutputReader {
    current: Option<TestCase>,
}

impl OutputReader {
    /// The events `line` gives: its outcome if it is a status line, and the line itself.
    pub fn read(&mut self, line: &str) -> Vec<RunEvent> {
        let mut events = Vec::new();
        if let Some(test) = output_heading(line) {
            self.current = Some(test);
        } else if let Some((test, passed)) = parse_status(line) {
            self.current = None;
            events.push(RunEvent::Ended { test, passed });
        }
        events.push(RunEvent::Output {
            test: self.current.clone(),
            line: line.to_owned(),
        });
        events
    }
}

/// Lists and runs the workspace's tests.
#[cfg_attr(test, mockall::automock)]
pub trait TestRunner: Send + Sync {
    /// Every test in the workspace.
    fn list(&self) -> BoxFuture<'static, Result<Vec<TestCase>, StudioError>>;
    /// Runs `request` headed, reporting each test as it ends.
    fn run(&self, request: RunRequest) -> BoxStream<'static, RunEvent>;
}

/// The arguments after `cargo` that list the workspace's tests.
#[must_use]
pub fn list_args() -> Vec<String> {
    ["nextest", "list", "--workspace", "--message-format", "json"]
        .map(str::to_owned)
        .to_vec()
}

/// The environment and arguments after `cargo` that run `request` headed.
#[must_use]
pub fn run_args(request: &RunRequest) -> (Vec<(String, String)>, Vec<String>) {
    let mode = if request.step { "step" } else { "1" };
    let env = vec![("ICEDWRIGHT_HEADED".to_owned(), mode.to_owned())];
    let mut args: Vec<String> = ["nextest", "run", "--workspace", "--no-fail-fast"]
        .map(str::to_owned)
        .to_vec();
    if !request.tests.is_empty() {
        let filter = request
            .tests
            .iter()
            .map(|t| format!("(binary_id(={}) & test(={}))", t.binary, t.name))
            .collect::<Vec<_>>()
            .join(" | ");
        args.push("-E".to_owned());
        args.push(filter);
    }
    (env, args)
}

/// `request` as the command a person would type, for studio to show.
#[must_use]
pub fn command_line(request: &RunRequest) -> String {
    let (env, args) = run_args(request);
    let quote = |arg: &String| {
        if arg.contains([' ', '(', ')', '|', '&', '=']) {
            format!("'{arg}'")
        } else {
            arg.clone()
        }
    };
    env.iter()
        .map(|(k, v)| format!("{k}={v}"))
        .chain(std::iter::once("cargo".to_owned()))
        .chain(args.iter().map(quote))
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Deserialize)]
struct Listing {
    #[serde(rename = "rust-suites")]
    suites: BTreeMap<String, Suite>,
}

#[derive(Deserialize)]
struct Suite {
    #[serde(default)]
    testcases: BTreeMap<String, Case>,
}

#[derive(Deserialize)]
struct Case {
    #[serde(default)]
    ignored: bool,
}

/// The tests in `cargo nextest list --message-format json` output, leaving out ignored ones.
pub fn parse_list(json: &[u8]) -> Result<Vec<TestCase>, StudioError> {
    let listing: Listing = serde_json::from_slice(json)
        .map_err(|e| StudioError::Runner(format!("nextest's test list did not parse: {e}")))?;
    Ok(listing
        .suites
        .into_iter()
        .flat_map(|(binary, suite)| {
            suite
                .testcases
                .into_iter()
                .filter(|(_, case)| !case.ignored)
                .map(move |(name, _)| TestCase::new(binary.clone(), name))
        })
        .collect())
}

/// A test's outcome from one of nextest's status lines, such as
/// `PASS [   0.040s] (1/3) examples-todo::first_test adds_an_item`.
#[must_use]
pub fn parse_status(line: &str) -> Option<(TestCase, bool)> {
    let line = line.trim_start();
    let (word, rest) = line.split_once(' ')?;
    let passed = match word {
        "PASS" | "LEAK" => true,
        "FAIL" | "TIMEOUT" | "ABORT" | "SIGSEGV" | "SIGABRT" | "SIGKILL" | "SIGTERM" => false,
        _ => return None,
    };
    let rest = rest.trim_start().strip_prefix('[')?;
    let (_, rest) = rest.split_once(']')?;
    let mut rest = rest.trim_start();
    if rest.starts_with('(') {
        rest = rest.split_once(')')?.1.trim_start();
    }
    let (binary, name) = rest.split_once(' ')?;
    let name = name.trim();
    if binary.is_empty() || name.is_empty() {
        return None;
    }
    Some((TestCase::new(binary, name), passed))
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

fn spawn_error(error: &std::io::Error) -> StudioError {
    StudioError::Runner(format!("cargo could not start: {error}"))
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
            parse_list(&output.stdout)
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
                Err(error) => RunEvent::Failed(StudioError::Runner(error.to_string())),
            };
            let _ = sender.unbounded_send(event);
        };
        futures::stream::once(run)
            .filter_map(|()| async { None })
            .chain(receiver)
            .boxed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_listing_yields_every_test_but_ignored_ones() -> Result<(), StudioError> {
        let json = br#"{"rust-suites":{
            "examples-todo::first_test":{"testcases":{
                "adds_an_item":{"kind":"test","ignored":false},
                "slow":{"kind":"test","ignored":true}}},
            "examples-todo":{"testcases":{"store::tests::reads":{"ignored":false}}},
            "empty":{}}}"#;
        assert_eq!(
            parse_list(json)?,
            vec![
                TestCase::new("examples-todo", "store::tests::reads"),
                TestCase::new("examples-todo::first_test", "adds_an_item"),
            ]
        );
        assert!(parse_list(b"not json").is_err_and(|e| e.to_string().contains("did not parse")));
        Ok(())
    }

    #[test]
    fn status_lines_name_the_test_and_its_outcome() {
        let pass = "        PASS [   0.040s] (1/3) examples-todo::first_test adds_an_item";
        assert_eq!(
            parse_status(pass),
            Some((
                TestCase::new("examples-todo::first_test", "adds_an_item"),
                true
            ))
        );
        let fail = "FAIL [   1.279s] examples-todo::trace_records a_failed_expect";
        assert_eq!(
            parse_status(fail),
            Some((
                TestCase::new("examples-todo::trace_records", "a_failed_expect"),
                false
            ))
        );
        for other in [
            "     Summary [   1.6s] 2 tests run: 2 passed",
            "    Starting 2 tests across 1 binary",
            "PASS",
            "",
        ] {
            assert_eq!(parse_status(other), None, "{other}");
        }
    }

    #[test]
    fn the_command_runs_the_chosen_tests_headed_and_reads_as_typed() {
        let one = RunRequest {
            tests: vec![TestCase::new("examples-todo::first_test", "adds_an_item")],
            step: true,
        };
        assert_eq!(
            command_line(&one),
            "ICEDWRIGHT_HEADED=step cargo nextest run --workspace --no-fail-fast -E \
             '(binary_id(=examples-todo::first_test) & test(=adds_an_item))'"
        );
        let all = RunRequest {
            tests: Vec::new(),
            step: false,
        };
        assert_eq!(
            command_line(&all),
            "ICEDWRIGHT_HEADED=1 cargo nextest run --workspace --no-fail-fast"
        );
    }

    #[test]
    fn output_is_kept_and_given_to_the_test_whose_heading_it_follows() {
        let adds = TestCase::new("examples-todo::first_test", "adds_an_item");
        let mut reader = OutputReader::default();
        let lines = [
            "error[E0425]: cannot find value `x` in this scope",
            "--- STDERR:              examples-todo::first_test adds_an_item ---",
            "thread 'adds_an_item' panicked at tests/first_test.rs:9:5",
            "        FAIL [   0.040s] (1/1) examples-todo::first_test adds_an_item",
            "     Summary [   0.1s] 1 test run: 0 passed, 1 failed",
        ];
        let events: Vec<RunEvent> = lines.iter().flat_map(|l| reader.read(l)).collect();
        let owner = |line: &str| {
            events.iter().find_map(|e| match e {
                RunEvent::Output { test, line: l } if l == line => Some(test.clone()),
                _ => None,
            })
        };
        assert_eq!(owner(lines[0]), Some(None), "a compile error is the run's");
        assert_eq!(owner(lines[2]), Some(Some(adds.clone())));
        assert_eq!(owner(lines[4]), Some(None));
        assert!(events.contains(&RunEvent::Ended {
            test: adds,
            passed: false
        }));
        assert_eq!(output_heading("--- STDOUT: a b"), None);
    }

    #[test]
    fn a_headed_test_is_matched_by_its_function_name() {
        let case = TestCase::new("examples-todo::first_test", "adds_an_item");
        assert!(case.is("adds_an_item"));
        assert!(case.is("first_test::adds_an_item"));
        assert!(!case.is("removes_an_item"));
    }
}
