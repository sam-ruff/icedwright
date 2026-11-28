//! A failing test, run as a child process, prints every section of the failure report and
//! leaves the screenshot and trace it names on disk.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

use icedwright::prelude::*;
use todo::Annotations;

const FIXTURE: &str = "the_failing_fixture";
const RUN_FIXTURE: &str = "TODO_RUN_FAILING_FIXTURE";

// milestone: Core
/// Looks for a misspelt item, and so fails, when `a_failing_test_prints_a_full_report` runs it;
/// otherwise it looks for the right one and passes.
#[test]
fn the_failing_fixture() -> icedwright::Result {
    let wanted = if std::env::var_os(RUN_FIXTURE).is_some() {
        "Buy milks"
    } else {
        "Buy milk"
    };
    let mut h = common::harness(Annotations::On)?;
    common::add(&mut h, "Buy milk")?;
    expect(h.get_by_role(role::ListItem).name(wanted)).to_be_visible()?;
    Ok(())
}

/// The path a report line names after `label`.
fn named_path(report: &str, label: &str) -> Option<PathBuf> {
    report
        .lines()
        .find_map(|line| line.trim().strip_prefix(label))
        .map(|path| PathBuf::from(path.trim()))
}

fn inside(path: &Path, dir: &Path) -> bool {
    path.starts_with(dir) && path.is_file()
}

// milestone: Core
#[test]
fn a_failing_test_prints_a_full_report() -> icedwright::Result {
    let out = tempfile::tempdir()?;
    let output = Command::new(std::env::current_exe()?)
        .args([FIXTURE, "--exact", "--nocapture"])
        .env(RUN_FIXTURE, "1")
        .env("ICEDWRIGHT_OUT_DIR", out.path())
        .env_remove("ICEDWRIGHT_TRACE")
        .output()?;
    assert!(!output.status.success(), "the fixture fails");
    let report = String::from_utf8_lossy(&output.stdout).into_owned()
        + &String::from_utf8_lossy(&output.stderr);
    for section in [
        "expect(get_by_role(role::ListItem).name(\"Buy milks\")).to_be_visible() failed",
        "of virtual time",
        "  at examples/todo/tests/report.rs:",
        "  Expected: visible",
        "  Received: not attached",
        "  Resolved to nothing:",
        "    Closest:",
        "listitem \"Buy milk\"   similarity 0.94",
        "  Around it:",
        "<- here",
        "  Call log:",
        "  Screenshot: ",
        "  Trace:      ",
        "cargo icedwright trace open ",
    ] {
        assert!(report.contains(section), "missing {section:?} in\n{report}");
    }
    let screenshot = named_path(&report, "Screenshot:");
    let trace = named_path(&report, "Trace:");
    for path in [screenshot, trace] {
        assert!(
            path.as_deref().is_some_and(|path| inside(path, out.path())),
            "{path:?} is a file under {}",
            out.path().display()
        );
    }
    Ok(())
}
