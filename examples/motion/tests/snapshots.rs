//! Visual snapshots of the dashboard, with the clock masked so its ticks never change the
//! picture, and a child process that changes the accent colour to see a failure's files.

mod common;

use std::path::Path;
use std::process::Command;

use icedwright::TempDir;
use icedwright::prelude::*;

const BASELINE_TEST: &str = "the_dashboard_matches_its_baseline";

// --8<-- [start:baseline]
fn masked() -> Screenshot {
    Screenshot::new().mask(sel!(r#"test-id="clock""#))
}

// milestone: Visual snapshots and the matrix
#[test]
fn the_dashboard_matches_its_baseline() -> icedwright::Result {
    // The chart eases in so slowly at first that two early frames can be identical, which
    // the snapshot would take for still, so the test lets it finish first.
    let mut h = common::still()?;
    h.to_match_image("dashboard", &masked())?;
    assert_eq!(h.state().chart_progress(), 1.0, "the chart has grown in");
    Ok(())
}
// --8<-- [end:baseline]

// --8<-- [start:mask]
// milestone: Visual snapshots and the matrix
#[test]
fn the_masked_clock_never_changes_the_picture() -> icedwright::Result {
    let mut h = common::still()?;
    let first = h.capture(&masked())?;
    h.advance(VirtualDuration::from_secs(3))?;
    assert_eq!(h.state().clock(), "00:00:03");
    assert_eq!(h.capture(&masked())?, first, "the clock is under the mask");
    assert_ne!(h.capture(&Screenshot::new())?, first);
    Ok(())
}
// --8<-- [end:mask]

// --8<-- [start:element]
// milestone: Visual snapshots and the matrix
#[test]
fn the_chart_alone_matches_its_baseline() -> icedwright::Result {
    let mut h = common::still()?;
    h.get_by_test_id(motion::Ids::Chart)
        .to_match_image("chart", &Screenshot::new())
}
// --8<-- [end:element]

// milestone: Visual snapshots and the matrix
#[test]
fn a_changed_accent_fails_and_writes_the_three_review_images() -> icedwright::Result {
    let out = TempDir::for_test(
        env!("CARGO_PKG_NAME"),
        "snapshots::a_changed_accent_fails_and_writes_the_three_review_images",
    )?;
    let child = Command::new(std::env::current_exe()?)
        .args([BASELINE_TEST, "--exact", "--nocapture"])
        .env(motion::ACCENT_VAR, "#d43a2b")
        .env("ICEDWRIGHT_OUT_DIR", out.path())
        .env_remove("ICEDWRIGHT_UPDATE")
        .output()?;
    let report = format!(
        "{}{}",
        String::from_utf8_lossy(&child.stdout),
        String::from_utf8_lossy(&child.stderr)
    );
    assert!(!child.status.success(), "the child passed:\n{report}");
    let failed = out
        .path()
        .join("snapshots-failed")
        .join(env!("CARGO_PKG_NAME"))
        .join(BASELINE_TEST)
        .join("dashboard");
    for image in ["actual.png", "expected.png", "diff.png"] {
        let path = failed.join(image);
        assert!(
            path.is_file(),
            "{} was not written:\n{report}",
            path.display()
        );
        assert!(names(&report, &path), "{image} is not named:\n{report}");
    }
    Ok(())
}

fn names(report: &str, path: &Path) -> bool {
    report.contains(&path.display().to_string())
}
