//! `cargo xtask determinism`: runs the end-to-end suite twice with every test writing its trace,
//! once one test at a time and once under load, then requires a trace per test in each run and
//! byte-identical traces apart from `real.json`.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read};
use std::path::PathBuf;
use std::process::{Command, Stdio};

use crate::error::{Error, Result};
use crate::tree::{DiskTree, Tree};

/// The end-to-end suite: every test target of the example apps and of the studio.
pub const FILTER: &str = "(package(/^examples-/) | package(icedwright-studio)) & kind(test)";
const OUT: &str = "target/icedwright/determinism";
const SKIPPED_MEMBER: &str = "real.json";
const STEPS_MEMBER: &str = "steps.jsonl";

/// Tests that boot no harness of their own: each runs another test of its binary as a child
/// process, with the child's output directory set to a temporary one, and checks what the
/// child printed and wrote. The child is a test in the suite itself, so its trace is compared.
pub const CHILD_PROCESS_TESTS: &[(&str, &str)] = &[
    (
        "examples-motion::snapshots",
        "a_changed_accent_fails_and_writes_the_three_review_images",
    ),
    (
        "examples-todo::report",
        "a_failing_test_prints_a_full_report",
    ),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Load {
    /// One test at a time on an otherwise idle machine.
    Quiet,
    /// Twice as many tests as cores while a burner keeps every core busy.
    Busy,
}

pub trait Suite {
    /// How many end-to-end tests a run executes.
    fn count_tests(&self) -> Result<usize>;
    fn run(&self, run: &str, load: Load) -> Result<()>;
    /// The run's trace files, keyed by path under its `traces/` directory.
    fn traces(&self, run: &str) -> Result<BTreeMap<String, Vec<u8>>>;
}

/// Runs both passes and returns every problem found. An empty list means the suite is deterministic.
pub fn check(suite: &dyn Suite) -> Result<Vec<String>> {
    let expected = suite.count_tests()?;
    suite.run("a", Load::Quiet)?;
    suite.run("b", Load::Busy)?;
    let a = suite.traces("a")?;
    let b = suite.traces("b")?;
    let mut problems = Vec::new();
    for (run, traces) in [("a", &a), ("b", &b)] {
        if traces.len() < expected {
            problems.push(format!(
                "run {run} wrote {} traces but nextest lists {expected} end-to-end tests; every test must write one with ICEDWRIGHT_TRACE=always",
                traces.len()
            ));
        }
    }
    if !problems.is_empty() || expected == 0 {
        if expected == 0 {
            problems.push(
                "nextest lists no end-to-end tests, so there is nothing to compare".to_owned(),
            );
        }
        return Ok(problems);
    }
    Ok(compare(&a, &b))
}

pub fn compare(a: &BTreeMap<String, Vec<u8>>, b: &BTreeMap<String, Vec<u8>>) -> Vec<String> {
    let names: BTreeSet<&String> = a.keys().chain(b.keys()).collect();
    let mut problems = Vec::new();
    for name in names {
        let test = name.strip_suffix(".iwtrace").unwrap_or(name);
        match (a.get(name), b.get(name)) {
            (Some(left), Some(right)) => {
                if let Some(difference) = first_difference(left, right) {
                    problems.push(format!("{test}: {difference}"));
                }
            }
            (Some(_), None) => problems.push(format!("{test}: trace only in run a")),
            (None, Some(_)) => problems.push(format!("{test}: trace only in run b")),
            (None, None) => {}
        }
    }
    problems
}

/// Describes where two traces first differ, ignoring `real.json`, or `None` when they match.
pub fn first_difference(a: &[u8], b: &[u8]) -> Option<String> {
    let (Ok(left), Ok(right)) = (members(a), members(b)) else {
        return (a != b).then(|| {
            format!(
                "not readable as traces; bytes differ from offset {}",
                first_differing_byte(a, b)
            )
        });
    };
    let names: BTreeSet<&String> = left
        .iter()
        .chain(right.iter())
        .map(|(name, _)| name)
        .collect();
    let left_names: Vec<&String> = left.iter().map(|(name, _)| name).collect();
    let right_names: Vec<&String> = right.iter().map(|(name, _)| name).collect();
    if left_names != right_names {
        return Some(format!(
            "archive members differ: {left_names:?} against {right_names:?}"
        ));
    }
    for name in names {
        let find = |members: &[(String, Vec<u8>)]| {
            members
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, bytes)| bytes.clone())
        };
        let (Some(left_bytes), Some(right_bytes)) = (find(&left), find(&right)) else {
            continue;
        };
        if left_bytes == right_bytes {
            continue;
        }
        if name == STEPS_MEMBER {
            return Some(first_differing_step(&left_bytes, &right_bytes));
        }
        return Some(format!(
            "member {name} differs from byte {}",
            first_differing_byte(&left_bytes, &right_bytes)
        ));
    }
    None
}

fn members(bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))?;
    let mut out = Vec::new();
    for index in 0..archive.len() {
        let mut file = archive.by_index(index)?;
        let name = file.name()?.into_owned();
        if name == SKIPPED_MEMBER {
            continue;
        }
        let mut contents = Vec::new();
        file.read_to_end(&mut contents)?;
        out.push((name, contents));
    }
    Ok(out)
}

fn first_differing_byte(a: &[u8], b: &[u8]) -> usize {
    a.iter()
        .zip(b)
        .position(|(x, y)| x != y)
        .unwrap_or_else(|| a.len().min(b.len()))
}

fn first_differing_step(a: &[u8], b: &[u8]) -> String {
    let left = String::from_utf8_lossy(a);
    let right = String::from_utf8_lossy(b);
    let mut left_lines = left.lines();
    let mut right_lines = right.lines();
    let mut step = 0;
    loop {
        match (left_lines.next(), right_lines.next()) {
            (Some(x), Some(y)) if x == y => step += 1,
            (x, y) => {
                let show = |line: Option<&str>| {
                    line.map_or_else(|| "(no step)".to_owned(), |l| l.chars().take(300).collect())
                };
                return format!(
                    "first differing step is {step}\n  run a: {}\n  run b: {}",
                    show(x),
                    show(y)
                );
            }
        }
    }
}

/// Reads the JSON from `cargo nextest list --message-format json` and counts the tests a run
/// would execute: those that match the filter, are not ignored and boot a harness, which
/// every test outside [`CHILD_PROCESS_TESTS`] does.
pub fn count_listed(json: &str) -> Result<usize> {
    let list: serde_json::Value = serde_json::from_str(json)?;
    let suites = list
        .get("rust-suites")
        .and_then(serde_json::Value::as_object)
        .ok_or_else(|| Error::new("nextest list output has no rust-suites"))?;
    let count = suites
        .iter()
        .filter_map(|(binary, suite)| {
            let cases = suite
                .get("testcases")
                .and_then(serde_json::Value::as_object)?;
            Some(cases.iter().map(move |(name, case)| (binary, name, case)))
        })
        .flatten()
        .filter(|(binary, name, _)| {
            !CHILD_PROCESS_TESTS
                .iter()
                .any(|(b, n)| b == binary && n == name)
        })
        .filter(|(_, _, case)| {
            let matches = case
                .pointer("/filter-match/status")
                .and_then(serde_json::Value::as_str)
                == Some("matches");
            let ignored = case
                .get("ignored")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false);
            matches && !ignored
        })
        .count();
    Ok(count)
}

#[derive(Debug)]
pub struct NextestSuite {
    root: PathBuf,
}

impl NextestSuite {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    fn out_dir(&self, run: &str) -> PathBuf {
        self.root.join(OUT).join(run)
    }

    fn cargo(&self) -> Command {
        let mut command = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
        command.current_dir(&self.root);
        command
    }
}

impl Suite for NextestSuite {
    fn count_tests(&self) -> Result<usize> {
        let output = self
            .cargo()
            .args([
                "nextest",
                "list",
                "--workspace",
                "--all-features",
                "--message-format",
                "json",
                "-E",
                FILTER,
            ])
            .stderr(Stdio::inherit())
            .output()?;
        if !output.status.success() {
            return Err(Error::new("cargo nextest list failed"));
        }
        count_listed(&String::from_utf8_lossy(&output.stdout))
    }

    fn run(&self, run: &str, load: Load) -> Result<()> {
        let out_dir = self.out_dir(run);
        if out_dir.exists() {
            std::fs::remove_dir_all(&out_dir)?;
        }
        std::fs::create_dir_all(&out_dir)?;
        let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
        let threads = match load {
            Load::Quiet => 1,
            Load::Busy => cores * 2,
        };
        let burner = match load {
            Load::Quiet => None,
            Load::Busy => Some(spawn_burner()?),
        };
        println!(
            "determinism: run {run} with {threads} test threads{}",
            if burner.is_some() {
                " and every core busy"
            } else {
                ""
            }
        );
        let status = self
            .cargo()
            .args([
                "nextest",
                "run",
                "--profile",
                "determinism",
                "--workspace",
                "--all-features",
                "--no-fail-fast",
                "-E",
                FILTER,
            ])
            .arg("--test-threads")
            .arg(threads.to_string())
            .env("ICEDWRIGHT_TRACE", "always")
            .env("ICEDWRIGHT_OUT_DIR", &out_dir)
            .status();
        if let Some(mut burner) = burner {
            drop(burner.stdin.take());
            burner.wait()?;
        }
        if !status?.success() {
            return Err(Error::new(format!(
                "the end-to-end suite failed in run {run}; fix the failing tests first"
            )));
        }
        Ok(())
    }

    fn traces(&self, run: &str) -> Result<BTreeMap<String, Vec<u8>>> {
        let tree = DiskTree::new(self.out_dir(run));
        let mut traces = BTreeMap::new();
        for path in tree.walk("traces")? {
            if path.ends_with(".iwtrace") {
                let bytes = tree.read_bytes(&path)?;
                traces.insert(path.trim_start_matches("traces/").to_owned(), bytes);
            }
        }
        Ok(traces)
    }
}

fn spawn_burner() -> Result<std::process::Child> {
    let exe = std::env::current_exe()?;
    Ok(Command::new(exe)
        .arg("burn")
        .stdin(Stdio::piped())
        .spawn()?)
}

/// `cargo xtask burn`: keeps every core busy until its standard input closes.
pub fn burn() -> Result<()> {
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    for _ in 0..cores {
        std::thread::spawn(|| {
            let mut x: u64 = 1;
            loop {
                x = std::hint::black_box(x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1));
            }
        });
    }
    let mut sink = Vec::new();
    std::io::stdin().read_to_end(&mut sink)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::io::Write;

    fn write_archive(members: &[(&str, &[u8])]) -> Result<Vec<u8>> {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, bytes) in members {
            writer.start_file(*name, zip::write::SimpleFileOptions::default())?;
            writer.write_all(bytes)?;
        }
        Ok(writer.finish()?.into_inner())
    }

    struct FakeSuite {
        tests: usize,
        a: BTreeMap<String, Vec<u8>>,
        b: BTreeMap<String, Vec<u8>>,
        runs: RefCell<Vec<(String, Load)>>,
    }

    impl Suite for FakeSuite {
        fn count_tests(&self) -> Result<usize> {
            Ok(self.tests)
        }
        fn run(&self, run: &str, load: Load) -> Result<()> {
            self.runs.borrow_mut().push((run.to_owned(), load));
            Ok(())
        }
        fn traces(&self, run: &str) -> Result<BTreeMap<String, Vec<u8>>> {
            Ok(if run == "a" {
                self.a.clone()
            } else {
                self.b.clone()
            })
        }
    }

    fn trace(steps: &str, real: &str) -> Vec<u8> {
        write_archive(&[
            ("meta.json", b"{}"),
            (STEPS_MEMBER, steps.as_bytes()),
            (SKIPPED_MEMBER, real.as_bytes()),
        ])
        .unwrap()
    }

    fn suite(tests: usize, a: &[(&str, Vec<u8>)], b: &[(&str, Vec<u8>)]) -> FakeSuite {
        let map = |items: &[(&str, Vec<u8>)]| {
            items
                .iter()
                .map(|(k, v)| ((*k).to_owned(), v.clone()))
                .collect()
        };
        FakeSuite {
            tests,
            a: map(a),
            b: map(b),
            runs: RefCell::new(Vec::new()),
        }
    }

    #[test]
    fn identical_traces_pass_and_run_quiet_then_busy() {
        let t = trace("{\"index\":0}\n{\"index\":1}\n", "{\"ms\":1}");
        let fake = suite(
            1,
            &[("todo/adds.iwtrace", t.clone())],
            &[("todo/adds.iwtrace", t)],
        );
        assert_eq!(check(&fake).unwrap(), Vec::<String>::new());
        assert_eq!(
            *fake.runs.borrow(),
            [("a".to_owned(), Load::Quiet), ("b".to_owned(), Load::Busy)]
        );
    }

    #[test]
    fn real_timings_are_not_compared() {
        let fake = suite(
            1,
            &[("t.iwtrace", trace("{}\n", "{\"ms\":1}"))],
            &[("t.iwtrace", trace("{}\n", "{\"ms\":900}"))],
        );
        assert_eq!(check(&fake).unwrap(), Vec::<String>::new());
    }

    #[test]
    fn fewer_traces_than_tests_fails_before_comparing() {
        let t = trace("{}\n", "");
        let fake = suite(
            2,
            &[("one.iwtrace", t.clone()), ("two.iwtrace", t.clone())],
            &[("one.iwtrace", t)],
        );
        let problems = check(&fake).unwrap();
        assert_eq!(problems.len(), 1);
        assert!(
            problems[0].contains("run b wrote 1 traces but nextest lists 2"),
            "{problems:?}"
        );
    }

    #[test]
    fn no_traces_at_all_fails() {
        let problems = check(&suite(3, &[], &[])).unwrap();
        assert_eq!(problems.len(), 2);
    }

    #[test]
    fn no_tests_at_all_fails() {
        assert_eq!(
            check(&suite(0, &[], &[])).unwrap(),
            ["nextest lists no end-to-end tests, so there is nothing to compare"]
        );
    }

    #[test]
    fn one_changed_byte_names_the_first_differing_step() {
        let a = trace(
            "{\"index\":0,\"x\":1}\n{\"index\":1,\"x\":2}\n{\"index\":2}\n",
            "",
        );
        let b = trace(
            "{\"index\":0,\"x\":1}\n{\"index\":1,\"x\":3}\n{\"index\":2}\n",
            "",
        );
        let fake = suite(
            1,
            &[("notes/ui/restoring.iwtrace", a)],
            &[("notes/ui/restoring.iwtrace", b)],
        );
        let problems = check(&fake).unwrap();
        assert_eq!(problems.len(), 1);
        assert!(
            problems[0].starts_with("notes/ui/restoring: first differing step is 1"),
            "{}",
            problems[0]
        );
        assert!(problems[0].contains("\"x\":3"), "{}", problems[0]);
    }

    #[test]
    fn unreadable_traces_fall_back_to_a_byte_offset() {
        assert_eq!(
            first_difference(b"abcd", b"abXd").as_deref(),
            Some("not readable as traces; bytes differ from offset 2")
        );
        assert_eq!(first_difference(b"same", b"same"), None);
    }

    #[test]
    fn a_trace_present_in_one_run_only_is_reported() {
        let t = trace("{}\n", "");
        let a = BTreeMap::from([("x.iwtrace".to_owned(), t.clone())]);
        let b = BTreeMap::from([("y.iwtrace".to_owned(), t)]);
        assert_eq!(
            compare(&a, &b),
            ["x: trace only in run a", "y: trace only in run b"]
        );
    }

    #[test]
    fn nextest_list_counts_matching_tests_that_are_not_ignored() {
        let json = r#"{"rust-suites": {
            "examples-todo::first_test": {"testcases": {
                "adds_an_item": {"ignored": false, "filter-match": {"status": "matches"}},
                "opens_a_window": {"ignored": true, "filter-match": {"status": "matches"}}
            }},
            "icedwright": {"testcases": {
                "unit": {"ignored": false, "filter-match": {"status": "mismatch", "reason": "expression"}}
            }}
        }}"#;
        assert_eq!(count_listed(json).unwrap(), 1);
        assert!(count_listed("{}").is_err());
    }

    #[test]
    fn tests_that_only_drive_a_child_process_are_not_counted() {
        let json = r#"{"rust-suites": {
            "examples-todo::report": {"testcases": {
                "a_failing_test_prints_a_full_report": {"ignored": false, "filter-match": {"status": "matches"}},
                "a_passing_test": {"ignored": false, "filter-match": {"status": "matches"}}
            }},
            "examples-todo::other": {"testcases": {
                "a_failing_test_prints_a_full_report": {"ignored": false, "filter-match": {"status": "matches"}}
            }}
        }}"#;
        assert_eq!(count_listed(json).unwrap(), 2);
    }
}
