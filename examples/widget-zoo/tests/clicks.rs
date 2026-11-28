//! The clicks page: separate single clicks on one button each count, while a second press on
//! the same point of a text input, or a double click on it, is refused rather than left to
//! iced's real-clock click counter.

mod common;

use icedwright::actions::ClickRefused;
use icedwright::prelude::*;
use icedwright::{ActionFailure, ClickCount};
use widget_zoo::Page;

// milestone: Core
#[test]
fn five_clicks_on_the_counter_button_count_five() -> icedwright::Result {
    let mut h = common::harness(Page::Clicks)?;
    let mut count = h.get_by_text("Count");
    for _ in 0..5 {
        count.click()?;
    }
    assert_eq!(h.state().clicks().count(), 5);
    expect(h.get_by_text("Clicks: 5")).to_be_visible()?;
    Ok(())
}

// --8<-- [start:separate-clicks]
// milestone: Core
#[test]
fn two_single_clicks_on_one_button_count_two() -> icedwright::Result {
    let mut h = common::harness(Page::Clicks)?;
    let first = h.get_by_text("Count").click()?;
    let second = h.get_by_text("Count").click()?;
    assert_eq!(h.state().clicks().count(), 2);
    assert!(
        second.report.nudged_from.is_some(),
        "the second press moved off the first: {:?} then {:?}",
        first.report.point,
        second.report.point
    );
    Ok(())
}
// --8<-- [end:separate-clicks]

// milestone: Core
#[test]
fn a_second_click_on_the_text_input_would_merge_and_is_refused() -> icedwright::Result {
    let mut h = common::harness(Page::Clicks)?;
    let mut input = h.get_by_role(role::TextBox);
    input.click()?;
    let error = common::action_error(input.click())?;
    assert!(
        matches!(
            error.reason,
            ActionFailure::Refused(ClickRefused::WouldMerge { .. })
        ),
        "{error}"
    );
    assert!(
        error
            .to_string()
            .contains("icedwright does not move presses in a text box"),
        "{error}"
    );
    assert_eq!(
        h.messages().len(),
        0,
        "a click on an input sends no message"
    );
    Ok(())
}

// milestone: Core
#[test]
fn a_double_click_on_the_text_input_gives_the_fixed_refusal() -> icedwright::Result {
    let mut h = common::harness(Page::Clicks)?;
    let error = common::action_error(
        h.get_by_role(role::TextBox)
            .click_with(Click::new().count(ClickCount::Double)),
    )?;
    let text = error.to_string();
    assert!(
        text.contains("iced 0.14 counts double and triple clicks with the real clock"),
        "{text}"
    );
    let error = common::action_error(h.get_by_role(role::TextBox).dblclick())?;
    assert!(error.to_string().contains("real clock"), "{error}");
    assert!(h.messages().is_empty(), "no press reached the app");
    Ok(())
}
