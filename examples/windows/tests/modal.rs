//! The modal reset confirmation: while it shows, the main window's controls under its scrim
//! cannot be clicked, and only the dialog's own buttons can.

mod common;

use icedwright::prelude::*;
use icedwright::{ActionError, Click};

fn action_error(result: icedwright::Result<icedwright::Done>) -> icedwright::Result<ActionError> {
    match result {
        Err(icedwright::Error::Action(error)) => Ok(error),
        Err(other) => Err(other),
        Ok(_) => Err(icedwright::Error::other(std::io::Error::other(
            "the click went through the modal confirmation",
        ))),
    }
}

// --8<-- [start:modal]
// milestone: Tasks, fakes and iced-cube
#[test]
fn the_confirmation_covers_the_main_window_until_it_is_cancelled() -> icedwright::Result {
    let mut h = common::harness()?;
    h.get_by_role(role::Button).name("Reset").click()?;
    expect(h.get_by_role(role::Dialog).name("Reset preferences?")).to_be_visible()?;

    let error = action_error(
        h.get_by_role(role::Button)
            .name("Preferences")
            .click_with(Click::new().timeout(VirtualDuration::from_millis(300))),
    )?;
    let report = error.to_string();
    assert!(
        report.contains("inert: behind dialog \"Reset preferences?\""),
        "{report}"
    );
    assert_eq!(h.state().window_count(), 1);

    h.get_by_role(role::Dialog)
        .get_by_role(role::Button)
        .name("Cancel")
        .click()?;
    expect(h.get_by_role(role::Dialog)).to_be_hidden()?;
    assert_eq!(h.state().resets(), 0);
    h.get_by_role(role::Button).name("Preferences").click()?;
    h.expect_windows().to_have_count(2)?;
    Ok(())
}
// --8<-- [end:modal]

// milestone: Tasks, fakes and iced-cube
#[test]
fn reset_inside_the_confirmation_resets_once() -> icedwright::Result {
    let mut h = common::harness()?;
    h.get_by_role(role::Button).name("Reset").click()?;
    h.get_by_role(role::Dialog)
        .get_by_role(role::Button)
        .name("Reset")
        .click()?;
    assert_eq!(h.state().resets(), 1);
    assert!(!h.state().confirming());
    expect(h.get_by_text("Resets: 1")).to_be_visible()?;
    Ok(())
}
