//! `cargo icedwright tests list` and `tests run`: the workspace's tests through cargo nextest,
//! with the commands and the reading of nextest's output that studio's runner uses, and the
//! traces each run wrote.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use icedwright_insight::runner::{
    OutputReader, RunEvent, TestCase, headless_args, list_args, parse_list, shell_line,
};
use serde::Serialize;

use crate::cli::TraceChoice;
use crate::error::CliError;
use crate::system::{Cargo, Fs, Lines, Terminal};

/// The schema of `tests list --json`.
pub const LIST_SCHEMA: &str = "icedwright/tests-list/1";
/// The schema of `tests run --json`.
pub const RUN_SCHEMA: &str = "icedwright/tests-run/1";

/// A test, as nextest names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TestEntry {
    /// The nextest binary, such as `examples-todo::first_test`.
    pub binary: String,
    /// The test inside it.
    pub name: String,
    /// Both, as nextest prints them.
    pub id: String,
}

impl TestEntry {
    fn new(test: &TestCase) -> Self {
        Self {
            binary: test.binary.clone(),
            name: test.name.clone(),
            id: test.id(),
        }
    }
}

/// Every test nextest lists, leaving out ignored ones.
pub fn list(cargo: &dyn Cargo) -> Result<Vec<TestCase>, CliError> {
    let output = cargo.output(&list_args()).map_err(CliError::CargoMissing)?;
    if output.code != 0 {
        let last = output.stderr.lines().rev().find(|l| !l.trim().is_empty());
        return Err(CliError::ListFailed(
            last.unwrap_or("no output; is cargo-nextest installed?")
                .to_owned(),
        ));
    }
    Ok(parse_list(&output.stdout)?)
}

/// The tests whose binary and name contain `filter`, every test without one.
#[must_use]
pub fn matching(tests: Vec<TestCase>, filter: Option<&str>) -> Vec<TestCase> {
    let Some(filter) = filter else {
        return tests;
    };
    tests
        .into_iter()
        .filter(|test| test.id().contains(filter))
        .collect()
}

/// `tests list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[must_use]
pub struct ListReport {
    /// [`LIST_SCHEMA`].
    pub schema: &'static str,
    /// The command that listed them.
    pub command: String,
    /// How many tests.
    pub count: usize,
    /// Each test, sorted by binary then name.
    pub tests: Vec<TestEntry>,
}

impl ListReport {
    /// The report for `tests`.
    pub fn new(tests: &[TestCase]) -> Self {
        Self {
            schema: LIST_SCHEMA,
            command: shell_line(&[], &list_args()),
            count: tests.len(),
            tests: tests.iter().map(TestEntry::new).collect(),
        }
    }

    /// One test per line, then the count.
    #[must_use]
    pub fn text(&self) -> String {
        let mut out = String::new();
        for test in &self.tests {
            let _ = writeln!(out, "{}", test.id);
        }
        let noun = if self.count == 1 { "test" } else { "tests" };
        let _ = writeln!(out, "{} {noun}", self.count);
        out
    }
}

/// One test's result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TestResult {
    /// The nextest binary.
    pub binary: String,
    /// The test inside it.
    pub name: String,
    /// Both, as nextest prints them.
    pub id: String,
    /// Whether it passed.
    pub passed: bool,
    /// The trace it wrote in this run, when it wrote one.
    pub trace: Option<String>,
    /// What it printed, kept for a failing test only.
    pub output: Vec<String>,
}

/// `tests run`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[must_use]
pub struct RunReport {
    /// [`RUN_SCHEMA`].
    pub schema: &'static str,
    /// The command that ran, as a person would type it.
    pub command: String,
    /// Whether nextest exited with 0.
    pub success: bool,
    /// Nextest's exit code.
    pub exit_code: i32,
    /// Tests that passed.
    pub passed: usize,
    /// Tests that failed.
    pub failed: usize,
    /// Each test that ended, in the order it ended.
    pub tests: Vec<TestResult>,
    /// Every trace file this run wrote or rewrote, sorted.
    pub traces: Vec<String>,
    /// What cargo printed outside any test, kept only when the run failed with no test
    /// failing, such as a compile error.
    pub run_output: Vec<String>,
}

impl RunReport {
    /// The summary printed once the run ends; each result was printed as it came.
    #[must_use]
    pub fn text(&self) -> String {
        let mut out = String::new();
        for test in self.tests.iter().filter(|t| !t.passed) {
            let _ = writeln!(out, "\nFAIL  {}", test.id);
            for line in &test.output {
                let _ = writeln!(out, "{line}");
            }
            if let Some(trace) = &test.trace {
                let _ = writeln!(out, "trace {trace}");
            }
        }
        for line in &self.run_output {
            let _ = writeln!(out, "{line}");
        }
        let _ = writeln!(out, "\n{} passed, {} failed", self.passed, self.failed);
        if self.traces.is_empty() {
            out.push_str("no traces written\n");
            return out;
        }
        out.push_str("traces written\n");
        for trace in &self.traces {
            let _ = writeln!(out, "  {trace}");
        }
        out
    }
}

/// Every trace under `dir` and when it was last written.
fn traces_in(fs: &dyn Fs, dir: &Path) -> Result<BTreeMap<PathBuf, SystemTime>, CliError> {
    Ok(fs
        .files_under(dir, "iwtrace")?
        .into_iter()
        .filter_map(|path| fs.modified(&path).ok().map(|at| (path, at)))
        .collect())
}

/// The trace among `written` that `test` wrote: the harness names it after the test's
/// function, under a directory named after its crate.
fn trace_of<'a>(test: &TestCase, written: &'a [PathBuf]) -> Option<&'a PathBuf> {
    let krate = test.binary.split("::").next().unwrap_or(&test.binary);
    written.iter().find(|path| {
        path.file_stem()
            .and_then(|stem| stem.to_str())
            .is_some_and(|stem| test.is(stem))
            && path.components().any(|c| c.as_os_str() == krate)
    })
}

/// What the harness prints on stderr when it writes a trace, before the path.
const TRACE_WRITTEN: &str = "icedwright: trace written to ";

/// Reads nextest's lines as they come, printing each result when streaming.
struct Collector<'t> {
    reader: OutputReader,
    term: &'t mut dyn Terminal,
    stream: bool,
    ended: Vec<(TestCase, bool)>,
    output: BTreeMap<TestCase, Vec<String>>,
    /// The traces tests said they wrote, in the output nextest shows for failing tests.
    reported: BTreeMap<TestCase, PathBuf>,
    run_output: Vec<String>,
}

impl Lines for Collector<'_> {
    fn line(&mut self, text: &str) {
        for event in self.reader.read(text) {
            match event {
                RunEvent::Retrying { test, attempt } => {
                    if self.stream {
                        self.term
                            .print(&format!("RETRY {} (attempt {attempt} failed)\n", test.id()));
                    }
                }
                RunEvent::Ended { test, passed } => {
                    if self.stream {
                        let word = if passed { "PASS" } else { "FAIL" };
                        self.term.print(&format!("{word}  {}\n", test.id()));
                    }
                    self.ended.retain(|(earlier, _)| *earlier != test);
                    self.ended.push((test, passed));
                }
                RunEvent::Output {
                    test: Some(test),
                    line,
                } => {
                    if let Some(path) = line.trim().strip_prefix(TRACE_WRITTEN) {
                        self.reported.insert(test.clone(), PathBuf::from(path));
                    }
                    self.output.entry(test).or_default().push(line);
                }
                RunEvent::Output { test: None, line } => self.run_output.push(line),
                RunEvent::Finished { .. } | RunEvent::Failed(_) => {}
            }
        }
    }
}

/// What `run` needs besides cargo, the files and the terminal.
#[derive(Debug, Clone, Copy)]
pub struct RunOptions<'a> {
    /// The tests to run; every test when empty.
    pub tests: &'a [TestCase],
    /// When traces are written, if not as the environment says.
    pub trace: Option<TraceChoice>,
    /// Where the harness writes traces.
    pub traces_dir: &'a Path,
    /// Whether results are printed as they come.
    pub stream: bool,
}

/// Runs `options.tests` headless, printing each result as it ends unless told not to, and
/// says which traces the run wrote.
pub fn run(
    cargo: &dyn Cargo,
    fs: &dyn Fs,
    term: &mut dyn Terminal,
    options: &RunOptions<'_>,
) -> Result<RunReport, CliError> {
    let env: Vec<(String, String)> = options
        .trace
        .map(|t| ("ICEDWRIGHT_TRACE".to_owned(), t.value().to_owned()))
        .into_iter()
        .collect();
    let args = headless_args(options.tests);
    let command = shell_line(&env, &args);
    if options.stream {
        term.print(&format!("running {command}\n"));
    }
    // The harness names the traces it writes by absolute path, so the scan must too for the
    // two to agree.
    let traces_dir = std::path::absolute(options.traces_dir)?;
    let before = traces_in(fs, &traces_dir)?;
    let mut collected = Collector {
        reader: OutputReader::default(),
        term,
        stream: options.stream,
        ended: Vec::new(),
        output: BTreeMap::new(),
        reported: BTreeMap::new(),
        run_output: Vec::new(),
    };
    let code = cargo
        .stream(&env, &args, &mut collected)
        .map_err(CliError::CargoMissing)?;
    let Collector {
        ended,
        mut output,
        reported,
        run_output,
        ..
    } = collected;
    let after = traces_in(fs, &traces_dir)?;
    let mut written: Vec<PathBuf> = after
        .into_iter()
        .filter(|(path, at)| before.get(path) != Some(at))
        .map(|(path, _)| path)
        .chain(reported.values().cloned())
        .collect();
    written.sort();
    written.dedup();
    let failed = ended.iter().filter(|(_, passed)| !passed).count();
    let tests = ended
        .into_iter()
        .map(|(test, passed)| TestResult {
            binary: test.binary.clone(),
            name: test.name.clone(),
            id: test.id(),
            passed,
            trace: reported
                .get(&test)
                .or_else(|| trace_of(&test, &written))
                .map(|p| p.display().to_string()),
            output: if passed {
                Vec::new()
            } else {
                output.remove(&test).unwrap_or_default()
            },
        })
        .collect::<Vec<_>>();
    Ok(RunReport {
        schema: RUN_SCHEMA,
        command,
        success: code == 0,
        exit_code: code,
        passed: tests.len() - failed,
        failed,
        traces: written.iter().map(|p| p.display().to_string()).collect(),
        run_output: if code != 0 && failed == 0 {
            run_output
        } else {
            Vec::new()
        },
        tests,
    })
}

/// The error a finished run gives: some test failed, or nextest failed outside any test.
pub fn outcome(report: &RunReport) -> Result<(), CliError> {
    if report.failed > 0 {
        return Err(CliError::TestsFailed(report.failed));
    }
    if !report.success {
        return Err(CliError::RunFailed(report.exit_code));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use mockall::predicate::eq;

    use super::*;
    use crate::system::{Captured, MockCargo, MockFs, MockTerminal};

    const LISTING: &[u8] = br#"{"rust-suites":{
        "examples-todo::first_test":{"testcases":{"adds_an_item":{"ignored":false},"slow":{"ignored":true}}},
        "examples-todo::trace_records":{"testcases":{"a_failed_expect":{"ignored":false}}}}}"#;

    fn listing(code: i32, stderr: &str) -> MockCargo {
        let mut cargo = MockCargo::new();
        let stderr = stderr.to_owned();
        cargo
            .expect_output()
            .withf(|args| args == list_args().as_slice())
            .return_once(move |_| {
                Ok(Captured {
                    code,
                    stdout: LISTING.to_vec(),
                    stderr,
                })
            });
        cargo
    }

    #[test]
    fn the_list_leaves_out_ignored_tests_and_filters_by_id() -> Result<(), CliError> {
        let tests = list(&listing(0, ""))?;
        assert_eq!(tests.len(), 2);
        let report = ListReport::new(&tests);
        assert_eq!(report.schema, LIST_SCHEMA);
        assert_eq!(
            report.text(),
            "examples-todo::first_test adds_an_item\n\
             examples-todo::trace_records a_failed_expect\n2 tests\n"
        );
        let only = matching(tests, Some("trace_records"));
        assert_eq!(
            only,
            vec![TestCase::new(
                "examples-todo::trace_records",
                "a_failed_expect"
            )]
        );
        Ok(())
    }

    #[test]
    fn a_failed_listing_says_what_nextest_said() {
        let error = list(&listing(101, "error: no such command: `nextest`\n\n")).err();
        assert_eq!(
            error.map(|e| e.to_string()).as_deref(),
            Some("cargo nextest list failed: error: no such command: `nextest`")
        );
    }

    #[test]
    fn cargo_that_cannot_start_is_its_own_error() {
        let mut cargo = MockCargo::new();
        cargo
            .expect_output()
            .returning(|_| Err(std::io::Error::from(std::io::ErrorKind::NotFound)));
        assert!(matches!(list(&cargo), Err(CliError::CargoMissing(_))));
    }

    /// The trace directory `run` scans when told `/out/traces`, which on Windows gains a drive.
    fn out_traces() -> PathBuf {
        std::path::absolute("/out/traces").unwrap_or_else(|_| PathBuf::from("/out/traces"))
    }

    /// `text` with the trace directory spelt as on Unix, so one snapshot serves every platform.
    fn unix_spelling(text: &str) -> String {
        text.replace(&out_traces().display().to_string(), "/out/traces")
            .replace(std::path::MAIN_SEPARATOR, "/")
    }

    /// A file system whose trace directory gains `written`, relative to it, during the run.
    fn traces(written: &'static [&'static str]) -> MockFs {
        let mut fs = MockFs::new();
        let mut calls = 0;
        fs.expect_files_under()
            .with(eq(out_traces()), eq("iwtrace"))
            .returning(move |dir, _| {
                calls += 1;
                let mut found = vec![dir.join("old/kept.iwtrace")];
                if calls > 1 {
                    found.extend(written.iter().map(|path| dir.join(path)));
                }
                Ok(found)
            });
        fs.expect_modified().returning(|path| {
            let seconds = if path.ends_with("kept.iwtrace") { 1 } else { 2 };
            Ok(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds))
        });
        fs
    }

    fn nextest_prints(lines: &[&str], code: i32) -> MockCargo {
        let lines: Vec<String> = lines.iter().map(|&line| line.to_owned()).collect();
        let mut cargo = MockCargo::new();
        cargo
            .expect_stream()
            .withf(|env, args, _| {
                env == [("ICEDWRIGHT_TRACE".to_owned(), "always".to_owned())]
                    && args.first().map(String::as_str) == Some("nextest")
            })
            .times(1)
            .returning(move |_, _, sink| {
                for text in &lines {
                    sink.line(text);
                }
                Ok(code)
            });
        cargo
    }

    const RUN: &[&str] = &[
        "   Compiling examples-todo v0.0.1",
        "        PASS [   0.040s] (1/2) examples-todo::first_test adds_an_item",
        "--- STDERR:              examples-todo::trace_records a_failed_expect ---",
        "thread 'a_failed_expect' panicked at tests/trace_records.rs:9:5",
        "        FAIL [   1.279s] (2/2) examples-todo::trace_records a_failed_expect",
        "     Summary [   1.3s] 2 tests run: 1 passed, 1 failed",
    ];

    #[test]
    fn a_run_reports_each_result_and_the_traces_it_wrote() -> Result<(), CliError> {
        let cargo = nextest_prints(RUN, 100);
        let fs = traces(&["examples-todo/a_failed_expect.iwtrace"]);
        let written = out_traces()
            .join("examples-todo/a_failed_expect.iwtrace")
            .display()
            .to_string();
        let mut term = MockTerminal::new();
        let printed = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let keep = std::sync::Arc::clone(&printed);
        term.expect_print().returning(move |text| {
            if let Ok(mut all) = keep.lock() {
                all.push_str(text);
            }
        });
        let options = RunOptions {
            tests: &[],
            trace: Some(TraceChoice::Always),
            traces_dir: Path::new("/out/traces"),
            stream: true,
        };
        let report = run(&cargo, &fs, &mut term, &options)?;
        assert_eq!((report.passed, report.failed), (1, 1));
        assert_eq!(report.traces, std::slice::from_ref(&written));
        let failed = &report.tests[1];
        assert_eq!(failed.trace, Some(written));
        assert_eq!(
            failed.output,
            [
                "--- STDERR:              examples-todo::trace_records a_failed_expect ---",
                "thread 'a_failed_expect' panicked at tests/trace_records.rs:9:5"
            ]
        );
        assert_eq!(report.tests[0].trace, None);
        assert!(report.run_output.is_empty());
        assert!(matches!(outcome(&report), Err(CliError::TestsFailed(1))));
        let streamed = printed.lock().map(|p| p.clone()).unwrap_or_default();
        assert_eq!(
            streamed,
            "running ICEDWRIGHT_TRACE=always cargo nextest run --workspace --no-fail-fast\n\
             PASS  examples-todo::first_test adds_an_item\n\
             FAIL  examples-todo::trace_records a_failed_expect\n"
        );
        insta::assert_snapshot!(unix_spelling(&report.text()));
        let json = serde_json::to_value(&report)?;
        assert_eq!(json["schema"], RUN_SCHEMA);
        assert_eq!(json["tests"][1]["passed"], false);
        Ok(())
    }

    /// Real nextest output with retries, kept beside the reader that parses it.
    const RETRIES: &str = include_str!("../../icedwright-insight/fixtures/nextest/retries.txt");
    const RETRIES_NO_COUNTER: &str =
        include_str!("../../icedwright-insight/fixtures/nextest/retries-no-counter.txt");
    const LEAK_FAIL: &str = include_str!("../../icedwright-insight/fixtures/nextest/leak-fail.txt");

    fn run_fixture(output: &str) -> Result<(RunReport, String), CliError> {
        let lines: Vec<&str> = output.lines().collect();
        let cargo = nextest_prints(&lines, 100);
        let mut term = MockTerminal::new();
        let printed = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let keep = std::sync::Arc::clone(&printed);
        term.expect_print().returning(move |text| {
            if let Ok(mut all) = keep.lock() {
                all.push_str(text);
            }
        });
        let options = RunOptions {
            tests: &[],
            trace: Some(TraceChoice::Always),
            traces_dir: Path::new("/out/traces"),
            stream: true,
        };
        let report = run(&cargo, &traces(&[]), &mut term, &options)?;
        let streamed = printed.lock().map(|p| p.clone()).unwrap_or_default();
        Ok((report, streamed))
    }

    fn results(report: &RunReport) -> Vec<(&str, bool)> {
        report
            .tests
            .iter()
            .map(|t| (t.name.as_str(), t.passed))
            .collect()
    }

    #[test]
    fn a_retried_test_is_one_result_decided_by_its_last_attempt() -> Result<(), CliError> {
        let (report, streamed) = run_fixture(RETRIES)?;
        assert_eq!((report.passed, report.failed), (3, 1));
        assert_eq!(
            results(&report),
            [
                ("tests::steady", true),
                ("tests::flaky", true),
                ("tests::broken", false),
                ("tests::leaky", true)
            ]
        );
        assert_eq!(
            streamed.lines().skip(1).collect::<Vec<_>>(),
            [
                "PASS  nxretry tests::steady",
                "RETRY nxretry tests::flaky (attempt 1 failed)",
                "RETRY nxretry tests::broken (attempt 1 failed)",
                "PASS  nxretry tests::flaky",
                "RETRY nxretry tests::broken (attempt 2 failed)",
                "FAIL  nxretry tests::broken",
                "PASS  nxretry tests::leaky",
            ]
        );
        Ok(())
    }

    #[test]
    fn without_a_counter_each_test_is_still_one_result() -> Result<(), CliError> {
        let (report, _) = run_fixture(RETRIES_NO_COUNTER)?;
        assert_eq!((report.passed, report.failed), (3, 1));
        let mut results = results(&report);
        results.sort_unstable();
        assert_eq!(
            results,
            [
                ("tests::broken", false),
                ("tests::flaky", true),
                ("tests::leaky", true),
                ("tests::steady", true)
            ]
        );
        Ok(())
    }

    #[test]
    fn a_test_failed_for_leaking_handles_is_a_failure() -> Result<(), CliError> {
        let (report, _) = run_fixture(LEAK_FAIL)?;
        assert_eq!((report.passed, report.failed), (1, 3));
        assert!(
            report
                .tests
                .iter()
                .any(|t| t.name == "tests::leaky" && !t.passed)
        );
        Ok(())
    }

    #[test]
    fn the_trace_a_failing_test_names_is_its_own() -> Result<(), CliError> {
        let cargo = nextest_prints(
            &[
                "--- STDERR:              examples-todo::ui adds ---",
                "icedwright: trace written to /elsewhere/adds.iwtrace",
                "        FAIL [   0.1s] (1/1) examples-todo::ui adds",
            ],
            100,
        );
        let options = RunOptions {
            tests: &[],
            trace: Some(TraceChoice::Always),
            traces_dir: Path::new("/out/traces"),
            stream: false,
        };
        let report = run(&cargo, &traces(&[]), &mut MockTerminal::new(), &options)?;
        assert_eq!(
            report.tests[0].trace.as_deref(),
            Some("/elsewhere/adds.iwtrace")
        );
        assert_eq!(report.traces, ["/elsewhere/adds.iwtrace"]);
        Ok(())
    }

    #[test]
    fn a_relative_trace_directory_lists_a_reported_trace_once() -> Result<(), CliError> {
        let dir = std::path::absolute("out/traces")?;
        let written = dir.join("examples-todo/adds.iwtrace");
        let reported = format!("icedwright: trace written to {}", written.display());
        let cargo = nextest_prints(
            &[
                "--- STDERR:              examples-todo::ui adds ---",
                &reported,
                "        FAIL [   0.1s] (1/1) examples-todo::ui adds",
            ],
            100,
        );
        let mut fs = MockFs::new();
        let mut calls = 0;
        fs.expect_files_under().returning(move |dir, _| {
            calls += 1;
            Ok(if calls > 1 {
                vec![dir.join("examples-todo/adds.iwtrace")]
            } else {
                Vec::new()
            })
        });
        fs.expect_modified()
            .returning(|_| Ok(SystemTime::UNIX_EPOCH + Duration::from_secs(2)));
        let options = RunOptions {
            tests: &[],
            trace: Some(TraceChoice::Always),
            traces_dir: Path::new("out/traces"),
            stream: false,
        };
        let report = run(&cargo, &fs, &mut MockTerminal::new(), &options)?;
        let expected = written.display().to_string();
        assert_eq!(report.traces, std::slice::from_ref(&expected));
        assert_eq!(report.tests[0].trace, Some(expected));
        Ok(())
    }

    #[test]
    fn a_run_that_never_got_to_a_test_keeps_cargo_s_output() -> Result<(), CliError> {
        let cargo = nextest_prints(&["error[E0425]: cannot find value `x`"], 101);
        let fs = traces(&[]);
        let options = RunOptions {
            tests: &[],
            trace: Some(TraceChoice::Always),
            traces_dir: Path::new("/out/traces"),
            stream: false,
        };
        let report = run(&cargo, &fs, &mut MockTerminal::new(), &options)?;
        assert_eq!(report.run_output, ["error[E0425]: cannot find value `x`"]);
        assert!(report.traces.is_empty());
        assert!(matches!(outcome(&report), Err(CliError::RunFailed(101))));
        Ok(())
    }

    #[test]
    fn chosen_tests_are_run_by_name() -> Result<(), CliError> {
        let chosen = [TestCase::new("examples-todo::first_test", "adds_an_item")];
        let mut cargo = MockCargo::new();
        cargo
            .expect_stream()
            .withf(|env, args, _| {
                env.is_empty()
                    && args
                        == headless_args(&[TestCase::new(
                            "examples-todo::first_test",
                            "adds_an_item",
                        )])
                        .as_slice()
            })
            .times(1)
            .returning(|_, _, _| Ok(0));
        let options = RunOptions {
            tests: &chosen,
            trace: None,
            traces_dir: Path::new("/out/traces"),
            stream: false,
        };
        let report = run(&cargo, &traces(&[]), &mut MockTerminal::new(), &options)?;
        assert!(
            report
                .command
                .ends_with("-E '(binary_id(=examples-todo::first_test) & test(=adds_an_item))'")
        );
        assert!(outcome(&report).is_ok());
        Ok(())
    }
}
