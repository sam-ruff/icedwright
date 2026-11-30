//! Exploration finds the planted panic, a change followed by "Undo" twice, and shrinks it to
//! those three steps.

mod common;

use faults::Faults;
use icedwright::prelude::*;
use icedwright_explore::{Explore, ExploreError, ExploreReport};

fn explore_planted(name: &str) -> Result<ExploreReport, ExploreError> {
    Explore::new(|| common::harness(Faults::UNDO_PANIC))
        .name(name)
        .seed(Seed::for_test(name))
        .run()
}

// --8<-- [start:explore]
// milestone: Audits and exploration
#[test]
fn exploration_finds_the_planted_panic() -> icedwright::Result {
    use icedwright_explore::{Explore, ExploreError};

    // A fixed seed, so the fault is found on every run whatever ICEDWRIGHT_SEED says.
    let result = Explore::new(|| common::harness(Faults::UNDO_PANIC))
        .seed(Seed::for_test("exploration_finds_the_planted_panic"))
        .cases(256)
        .steps(1..=10)
        .avoid(&sel!(r#"role=button[name="Open dialog"]"#))
        .run();
    let Err(ExploreError::Failed(failure)) = result else {
        return Err(icedwright::Error::other(std::io::Error::other(format!(
            "the planted panic was not found: {result:?}"
        ))));
    };
    assert_eq!(failure.invariant, "the program does not panic");
    assert_eq!(
        failure.steps,
        [
            "click role=button[name=\"Add\"]",
            "click role=button[name=\"Undo\"]",
            "click role=button[name=\"Undo\"]",
        ],
        "{failure}"
    );
    Ok(())
}
// --8<-- [end:explore]

// milestone: Audits and exploration
#[test]
fn the_saved_case_replays_before_any_new_one() {
    let found = match explore_planted("faults::explore::replayed") {
        Err(ExploreError::Failed(failure)) => failure,
        other => panic!("the planted panic was not found: {other:?}"),
    };
    let Some(Ok(path)) = &found.saved else {
        panic!("the case was not saved: {:?}", found.saved);
    };
    let replayed = match Explore::new(|| common::harness(Faults::UNDO_PANIC))
        .name("faults::explore::replayed")
        .cases(0)
        .regressions(path)
        .run()
    {
        Err(ExploreError::Failed(failure)) => failure,
        other => panic!("the regression did not fail again: {other:?}"),
    };
    assert_eq!(replayed.regression.as_deref(), Some(path.as_path()));
    assert_eq!(replayed.steps, found.steps);
}

// milestone: Audits and exploration
#[test]
fn without_the_fault_exploration_finds_nothing() {
    let report = Explore::new(|| common::harness(Faults::NONE))
        .cases(16)
        .run();
    match report {
        Ok(report) => assert_eq!(report.cases, 16, "{report}"),
        Err(error) => panic!("{error}"),
    }
}
