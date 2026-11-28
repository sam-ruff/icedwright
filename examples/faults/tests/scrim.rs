//! The dialog's scrim inside a `stack`: annotated, a click under it is covered by the scrim;
//! unannotated, inference cannot see it, so the click fails naming the gap, and `force()`
//! sends it anyway and reports that nothing took it.

mod common;

use faults::Faults;
use icedwright::prelude::*;
use icedwright::{ActionFailure, Blocker};

fn quick() -> Click {
    Click::new().timeout(VirtualDuration::from_millis(200))
}

// --8<-- [start:scrim]
// milestone: Audits and exploration
#[test]
fn a_click_under_the_unannotated_scrim_names_the_gap() -> icedwright::Result {
    let mut h = common::harness(Faults::UNANNOTATED_SCRIM)?;
    h.get_by_role(role::Button).name("Open dialog").click()?;
    expect(h.get_by_role(role::Dialog).name("A dialog")).to_be_visible()?;
    let result = h
        .get_by_role(role::Button)
        .name("Behind")
        .click_with(quick());
    let Err(icedwright::Error::Action(error)) = result else {
        return Err(icedwright::Error::other(std::io::Error::other(format!(
            "the click under the scrim was expected to fail, got {result:?}"
        ))));
    };
    let ActionFailure::Timeout { last, .. } = &error.reason else {
        return Err(icedwright::Error::Action(error));
    };
    let Blocker::Check(check) = last.as_ref() else {
        return Err(icedwright::Error::Action(error));
    };
    let text = check.to_string();
    assert!(text.contains("role::Scrim"), "{text}");
    assert_eq!(h.state().presses().behind, 0);
    Ok(())
}
// --8<-- [end:scrim]

// milestone: Audits and exploration
#[test]
fn a_forced_click_under_the_unannotated_scrim_reports_the_swallowed_press() -> icedwright::Result {
    let mut h = common::harness(Faults::UNANNOTATED_SCRIM)?;
    h.get_by_role(role::Button).name("Open dialog").click()?;
    let done = h
        .get_by_role(role::Button)
        .name("Behind")
        .click_with(Click::new().force())?;
    assert!(
        done.report
            .statuses
            .contains(&iced::event::Status::Captured),
        "the scrim captured the press: {:?}",
        done.report
    );
    assert!(done.report.messages.is_empty(), "{:?}", done.report);
    assert_eq!(h.state().presses().behind, 0);
    assert!(h.state().dialog_open());
    Ok(())
}

// milestone: Audits and exploration
#[test]
fn a_click_under_the_annotated_scrim_is_covered_and_passes_once_it_closes() -> icedwright::Result {
    let mut h = common::harness(Faults::NONE)?;
    h.get_by_role(role::Button).name("Open dialog").click()?;
    let result = h
        .get_by_role(role::Button)
        .name("Behind")
        .include_hidden(true)
        .click_with(quick());
    let Err(icedwright::Error::Action(error)) = result else {
        return Err(icedwright::Error::other(std::io::Error::other(format!(
            "the click under the scrim was expected to fail, got {result:?}"
        ))));
    };
    let text = error.to_string();
    assert!(text.contains("scrim"), "{text}");
    h.get_by_role(role::Button).name("Close dialog").click()?;
    h.get_by_role(role::Button).name("Behind").click()?;
    assert_eq!(h.state().presses().behind, 1);
    Ok(())
}
