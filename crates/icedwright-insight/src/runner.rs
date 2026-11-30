//! The workspace's tests as `cargo nextest` lists and runs them: the commands, and what its
//! output says. Running them is each tool's own business; this module only builds the
//! arguments and reads the lines.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::error::InsightError;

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
    /// An attempt at a test failed and nextest runs it again.
    Retrying {
        /// The test.
        test: TestCase,
        /// The attempt that failed.
        attempt: u32,
    },
    /// A test ended. When nextest prints no counter, a failed attempt it will retry looks
    /// like a last one, so a later `Ended` for the same test replaces an earlier one.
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
    Failed(InsightError),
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

/// Whether `line` opens a block of captured output under the status line before it, as
/// nextest prints it now: `  stdout ───`, `  stderr ───` or `  output ───`.
fn section_heading(line: &str) -> bool {
    let text = line.trim();
    text.ends_with('─')
        && matches!(
            text.trim_end_matches('─').trim(),
            "stdout" | "stderr" | "output"
        )
}

/// Whether `line` is one of nextest's horizontal rules, which close any output block.
fn rule(line: &str) -> bool {
    let text = line.trim();
    !text.is_empty() && text.chars().all(|c| c == '─')
}

/// Follows nextest's output, telling which test each line belongs to.
#[derive(Debug, Default)]
pub struct OutputReader {
    current: Option<TestCase>,
    /// The test of the last status line, whose output may follow it.
    last: Option<TestCase>,
    /// Whether nextest printed its summary, after which status lines repeat earlier ones.
    summarised: bool,
}

impl OutputReader {
    /// The events `line` gives: its outcome if it is a status line, and the line itself.
    pub fn read(&mut self, line: &str) -> Vec<RunEvent> {
        let mut events = Vec::new();
        if let Some(test) = output_heading(line) {
            self.current = Some(test);
        } else if section_heading(line) {
            self.current.clone_from(&self.last);
        } else if let Some(Status {
            test,
            attempt,
            outcome,
        }) = parse_status(line)
        {
            self.current = None;
            self.last = Some(test.clone());
            if !self.summarised {
                events.push(match outcome {
                    Outcome::Retrying => RunEvent::Retrying {
                        test,
                        attempt: attempt.unwrap_or(1),
                    },
                    Outcome::Passed => RunEvent::Ended { test, passed: true },
                    Outcome::Failed => RunEvent::Ended {
                        test,
                        passed: false,
                    },
                });
            }
        } else if line.trim_start().starts_with("Summary [") {
            self.current = None;
            self.last = None;
            self.summarised = true;
        } else if rule(line) {
            self.current = None;
            self.last = None;
        }
        events.push(RunEvent::Output {
            test: self.current.clone(),
            line: line.to_owned(),
        });
        events
    }
}

/// The arguments after `cargo` that list the workspace's tests.
#[must_use]
pub fn list_args() -> Vec<String> {
    ["nextest", "list", "--workspace", "--message-format", "json"]
        .map(str::to_owned)
        .to_vec()
}

/// The arguments after `cargo` that run `tests` headless, every test in the workspace when
/// it is empty, without stopping at the first failure.
#[must_use]
pub fn headless_args(tests: &[TestCase]) -> Vec<String> {
    let mut args: Vec<String> = ["nextest", "run", "--workspace", "--no-fail-fast"]
        .map(str::to_owned)
        .to_vec();
    if !tests.is_empty() {
        let filter = tests
            .iter()
            .map(|t| format!("(binary_id(={}) & test(={}))", t.binary, t.name))
            .collect::<Vec<_>>()
            .join(" | ");
        args.push("-E".to_owned());
        args.push(filter);
    }
    args
}

/// The environment and arguments after `cargo` that run `request` headed.
#[must_use]
pub fn run_args(request: &RunRequest) -> (Vec<(String, String)>, Vec<String>) {
    let mode = if request.step { "step" } else { "1" };
    let env = vec![("ICEDWRIGHT_HEADED".to_owned(), mode.to_owned())];
    (env, headless_args(&request.tests))
}

/// A cargo command as a person would type it, with its environment first.
#[must_use]
pub fn shell_line(env: &[(String, String)], args: &[String]) -> String {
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

/// `request` as the command a person would type, for studio to show.
#[must_use]
pub fn command_line(request: &RunRequest) -> String {
    let (env, args) = run_args(request);
    shell_line(&env, &args)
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
pub fn parse_list(json: &[u8]) -> Result<Vec<TestCase>, InsightError> {
    let listing: Listing = serde_json::from_slice(json)
        .map_err(|e| InsightError::Runner(format!("nextest's test list did not parse: {e}")))?;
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

/// How one attempt at a test went, by one of nextest's status lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The test passed, on its last attempt when it was retried.
    Passed,
    /// The test failed.
    Failed,
    /// This attempt failed and nextest runs the test again.
    Retrying,
}

/// One of nextest's status lines, such as
/// `PASS [   0.040s] (1/3) examples-todo::first_test adds_an_item` or
/// `TRY 1 FAIL [   0.028s] (───) examples-todo::first_test adds_an_item`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    /// The test.
    pub test: TestCase,
    /// The attempt, when nextest retries the test.
    pub attempt: Option<u32>,
    /// How the attempt went.
    pub outcome: Outcome,
}

/// Signal names as nextest shortens them on a retried attempt, such as `TRY 2 SEGV`.
const SIGNALS: [&str; 15] = [
    "HUP", "INT", "QUIT", "ILL", "TRAP", "ABRT", "BUS", "FPE", "KILL", "USR1", "SEGV", "USR2",
    "PIPE", "ALRM", "TERM",
];

/// Whether nextest's status word says the attempt passed, `None` when the line is not an
/// outcome, such as `SLOW`, `START` or `DELAY`. Both the full words of a first attempt and
/// the short ones of a retried attempt are read: `LEAK-FAIL` and `LKFAIL`, `FAIL + LEAK`
/// and `FL+LK`, `TIMEOUT` and `TMT`, `SIGSEGV` and `SEGV`.
fn passed(word: &str) -> Option<bool> {
    match word {
        "PASS" | "LEAK" | "TIMEOUT-PASS" | "TMPASS" => Some(true),
        "FAIL" | "FAIL + LEAK" | "FL+LK" | "LEAK-FAIL" | "LKFAIL" | "TIMEOUT" | "TMT" | "XFAIL"
        | "ABORT" => Some(false),
        _ if word.starts_with("FLAKY ") => Some(true),
        _ if word.starts_with("FLKY-FL ") => Some(false),
        _ if word.starts_with("SIG") || word.starts_with("ABORT SIG") => Some(false),
        _ if SIGNALS.contains(&word) => Some(false),
        _ => None,
    }
}

/// The status a nextest line reports, `None` for any other line.
#[must_use]
pub fn parse_status(line: &str) -> Option<Status> {
    let (word, rest) = line.trim_start().split_once('[')?;
    let word = word.trim();
    let (attempt, word) = match word.strip_prefix("TRY ") {
        Some(after) => {
            let (number, word) = after.split_once(' ')?;
            (Some(number.parse::<u32>().ok()?), word.trim())
        }
        None => (None, word),
    };
    let passed = passed(word)?;
    let (_, rest) = rest.split_once(']')?;
    let mut rest = rest.trim_start();
    let mut retrying = false;
    if let Some(after) = rest.strip_prefix('(') {
        let (counter, after) = after.split_once(')')?;
        // A failed attempt that will be retried has dashes where the counter goes.
        retrying = !counter.is_empty() && counter.chars().all(|c| c == '─');
        rest = after.trim_start();
    }
    let (binary, name) = rest.split_once(' ')?;
    let name = name.trim();
    if binary.is_empty() || name.is_empty() {
        return None;
    }
    let outcome = match (passed, retrying) {
        (true, _) => Outcome::Passed,
        (false, true) => Outcome::Retrying,
        (false, false) => Outcome::Failed,
    };
    Some(Status {
        test: TestCase::new(binary, name),
        attempt,
        outcome,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_listing_yields_every_test_but_ignored_ones() -> Result<(), InsightError> {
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
            Some(Status {
                test: TestCase::new("examples-todo::first_test", "adds_an_item"),
                attempt: None,
                outcome: Outcome::Passed,
            })
        );
        let fail = "FAIL [   1.279s] examples-todo::trace_records a_failed_expect";
        assert_eq!(
            parse_status(fail),
            Some(Status {
                test: TestCase::new("examples-todo::trace_records", "a_failed_expect"),
                attempt: None,
                outcome: Outcome::Failed,
            })
        );
        let retry = "  TRY 1 FAIL [   0.028s] (───) nxretry tests::flaky";
        assert_eq!(
            parse_status(retry),
            Some(Status {
                test: TestCase::new("nxretry", "tests::flaky"),
                attempt: Some(1),
                outcome: Outcome::Retrying,
            })
        );
        for other in [
            "     Summary [   1.6s] 2 tests run: 2 passed",
            "    Starting 2 tests across 1 binary",
            "   DELAY 2/3 by   0.200s (───) nxretry tests::flaky",
            "        SLOW [> 60.000s] (───) nxretry tests::slow",
            "  TRY 2 SLOW [> 60.000s] (───) nxretry tests::slow",
            "  TRY 2 START [         ] (───) nxretry tests::flaky",
            "TRY x FAIL [   0.1s] (1/1) a b",
            "PASS",
            "",
        ] {
            assert_eq!(parse_status(other), None, "{other}");
        }
    }

    #[test]
    fn every_outcome_word_nextest_prints_is_read() {
        let outcome = |word: &str| {
            parse_status(&format!("{word} [   0.1s] (1/1) a b")).map(|status| status.outcome)
        };
        for word in [
            "PASS",
            "LEAK",
            "TIMEOUT-PASS",
            "TRY 2 PASS",
            "TRY 2 LEAK",
            "TRY 2 TMPASS",
            "FLAKY 2/3",
        ] {
            assert_eq!(outcome(word), Some(Outcome::Passed), "{word}");
        }
        for word in [
            "FAIL",
            "FAIL + LEAK",
            "LEAK-FAIL",
            "TIMEOUT",
            "XFAIL",
            "ABORT",
            "SIGSEGV",
            "ABORT SIG 64",
            "TRY 3 FAIL",
            "TRY 3 FL+LK",
            "TRY 3 LKFAIL",
            "TRY 3 TMT",
            "TRY 3 SEGV",
            "TRY 3 SIG 64",
            "FLKY-FL 2/3",
        ] {
            assert_eq!(outcome(word), Some(Outcome::Failed), "{word}");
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
    fn a_headless_run_sets_no_environment() {
        assert_eq!(
            shell_line(&[], &headless_args(&[])),
            "cargo nextest run --workspace --no-fail-fast"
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
    fn output_under_a_status_line_belongs_to_that_test() {
        let adds = TestCase::new("examples-todo::first_test", "adds_an_item");
        let mut reader = OutputReader::default();
        let lines = [
            "        FAIL [   0.040s] (1/2) examples-todo::first_test adds_an_item",
            "  stdout ───",
            "",
            "    running 1 test",
            "  stderr ───",
            "    icedwright: trace written to /out/traces/examples-todo/adds_an_item.iwtrace",
            "        PASS [   0.050s] (2/2) examples-todo::first_test removes_an_item",
            "────────────",
            "     Summary [   0.1s] 2 tests run: 1 passed, 1 failed",
            "        FAIL [   0.040s] (1/2) examples-todo::first_test adds_an_item",
            "error: test run failed",
        ];
        let events: Vec<RunEvent> = lines.iter().flat_map(|l| reader.read(l)).collect();
        let owners: Vec<Option<TestCase>> = events
            .into_iter()
            .filter_map(|e| match e {
                RunEvent::Output { test, .. } => Some(test),
                _ => None,
            })
            .collect();
        let mine = Some(adds);
        assert_eq!(
            owners,
            [
                None,
                mine.clone(),
                mine.clone(),
                mine.clone(),
                mine.clone(),
                mine,
                None,
                None,
                None,
                None,
                None
            ]
        );
    }

    #[test]
    fn the_failures_nextest_repeats_after_its_summary_end_no_test_again() {
        let mut reader = OutputReader::default();
        let lines = [
            "        FAIL [   0.040s] (1/2) examples-todo::first_test adds_an_item",
            "        PASS [   0.050s] (2/2) examples-todo::first_test removes_an_item",
            "────────────",
            "     Summary [   0.1s] 2 tests run: 1 passed, 1 failed",
            "        FAIL [   0.040s] (1/2) examples-todo::first_test adds_an_item",
            "error: test run failed",
        ];
        let ended: Vec<(String, bool)> = lines
            .iter()
            .flat_map(|l| reader.read(l))
            .filter_map(|e| match e {
                RunEvent::Ended { test, passed } => Some((test.name, passed)),
                _ => None,
            })
            .collect();
        assert_eq!(
            ended,
            [
                ("adds_an_item".to_owned(), false),
                ("removes_an_item".to_owned(), true)
            ]
        );
    }

    /// Output from cargo-nextest 0.9.152 running four tests: `steady` passes, `flaky` fails
    /// its first attempt only, `broken` always fails and `leaky` leaves a child process
    /// holding its output open.
    const RETRIES: &str = include_str!("../fixtures/nextest/retries.txt");
    /// The same run with `--show-progress none`, so no line carries a counter.
    const RETRIES_NO_COUNTER: &str = include_str!("../fixtures/nextest/retries-no-counter.txt");
    /// With a delay between retries and leaked handles failing a test.
    const LEAK_FAIL_RETRIES: &str = include_str!("../fixtures/nextest/leak-fail-retries.txt");
    /// With leaked handles failing a test and no retries.
    const LEAK_FAIL: &str = include_str!("../fixtures/nextest/leak-fail.txt");

    fn events_of(output: &str) -> Vec<RunEvent> {
        let mut reader = OutputReader::default();
        output.lines().flat_map(|line| reader.read(line)).collect()
    }

    fn ended(events: &[RunEvent]) -> Vec<(String, bool)> {
        events
            .iter()
            .filter_map(|e| match e {
                RunEvent::Ended { test, passed } => Some((test.name.clone(), *passed)),
                _ => None,
            })
            .collect()
    }

    /// Each test's outcome, the last one reported winning, as studio and the CLI keep them.
    fn outcomes(events: &[RunEvent]) -> BTreeMap<String, bool> {
        ended(events).into_iter().collect()
    }

    fn named(results: &[(&str, bool)]) -> BTreeMap<String, bool> {
        results
            .iter()
            .map(|(name, passed)| (format!("tests::{name}"), *passed))
            .collect()
    }

    #[test]
    fn a_retried_test_ends_once_with_its_last_attempt() {
        let events = events_of(RETRIES);
        assert_eq!(
            ended(&events),
            [
                ("tests::steady".to_owned(), true),
                ("tests::flaky".to_owned(), true),
                ("tests::broken".to_owned(), false),
                ("tests::leaky".to_owned(), true),
            ]
        );
    }

    #[test]
    fn each_failed_attempt_nextest_retries_is_reported() {
        let retried: Vec<(String, u32)> = events_of(LEAK_FAIL_RETRIES)
            .into_iter()
            .filter_map(|e| match e {
                RunEvent::Retrying { test, attempt } => Some((test.name, attempt)),
                _ => None,
            })
            .collect();
        let expected = [
            ("flaky", 1),
            ("broken", 1),
            ("leaky", 1),
            ("broken", 2),
            ("leaky", 2),
        ]
        .map(|(name, attempt)| (format!("tests::{name}"), attempt));
        assert_eq!(retried, expected);
    }

    #[test]
    fn without_a_counter_the_last_attempt_still_decides() {
        assert_eq!(
            outcomes(&events_of(RETRIES_NO_COUNTER)),
            named(&[
                ("steady", true),
                ("flaky", true),
                ("broken", false),
                ("leaky", true)
            ])
        );
    }

    #[test]
    fn leaked_handles_that_fail_a_test_fail_it() {
        assert_eq!(
            ended(&events_of(LEAK_FAIL_RETRIES)),
            [
                ("tests::steady".to_owned(), true),
                ("tests::flaky".to_owned(), true),
                ("tests::broken".to_owned(), false),
                ("tests::leaky".to_owned(), false),
            ]
        );
        assert_eq!(
            ended(&events_of(LEAK_FAIL)),
            [
                ("tests::steady".to_owned(), true),
                ("tests::flaky".to_owned(), false),
                ("tests::broken".to_owned(), false),
                ("tests::leaky".to_owned(), false),
            ]
        );
    }

    #[test]
    fn output_of_every_attempt_belongs_to_its_test() {
        let broken = TestCase::new("nxretry", "tests::broken");
        let traces = events_of(RETRIES)
            .into_iter()
            .filter(|e| {
                matches!(e, RunEvent::Output { test, line }
                    if test.as_ref() == Some(&broken) && line.contains("trace written"))
            })
            .count();
        assert_eq!(traces, 3);
    }

    #[test]
    fn a_headed_test_is_matched_by_its_function_name() {
        let case = TestCase::new("examples-todo::first_test", "adds_an_item");
        assert!(case.is("adds_an_item"));
        assert!(case.is("first_test::adds_an_item"));
        assert!(!case.is("removes_an_item"));
    }
}
