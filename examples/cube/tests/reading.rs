//! Selectable text on the reading page. Its selection area counts clicks with iced's real
//! clock, so a double click is refused until iced-cube feeds it the app's clock (upstream.md,
//! `cube-click-clock`).

mod common;

use icedwright::actions::{ActionFailure, ClickRefused};
use icedwright::prelude::*;
use icedwright::{ActionError, Error};

// milestone: Tasks, fakes and iced-cube
#[test]
fn double_clicking_a_word_is_refused_with_the_fixed_error() -> icedwright::Result {
    let mut h = common::harness()?;
    common::show(&mut h, "Reading")?;
    let error = h
        .get_by_text(TextMatch::contains("Double click a word"))
        .dblclick()
        .err();
    let refused = matches!(
        &error,
        Some(Error::Action(ActionError {
            reason: ActionFailure::Refused(ClickRefused::RealClockClickCount { .. }),
            ..
        }))
    );
    assert!(refused, "{error:?}");
    let message = error.map(|e| e.to_string()).unwrap_or_default();
    assert!(message.contains("click-clock = \"iced\""), "{message}");
    expect(h.get_by_text("Selected: nothing")).to_be_visible()?;
    Ok(())
}
